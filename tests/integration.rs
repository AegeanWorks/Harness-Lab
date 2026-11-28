//! End-to-end checks through the compiled CLI binary.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn lab_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("harness-lab-cli-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(bin: &str, args: &[&str]) -> String {
    let output = Command::new(bin)
        .args(args)
        .output()
        .expect("failed to run harness-lab");
    assert!(
        output.status.success(),
        "command failed: {:?}\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn cli_tasks_are_concrete() {
    let out = run(env!("CARGO_BIN_EXE_harness-lab"), &["tasks"]);
    assert!(out.contains("sum-pair"));
    assert!(out.contains("max-of-two"));
    assert_eq!(out.lines().count(), 5);
}

#[test]
fn cli_demo_logs_every_task_and_report_summarizes() {
    let dir = lab_dir("demo");
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();

    run(bin, &["init", "--dir", &d]);
    let demo_out = run(bin, &["demo", "--dir", &d, "--model", "local-alpha"]);
    assert!(demo_out.contains("sum-pair"));
    assert!(demo_out.contains("harness now has 5 functions"));

    let report = run(bin, &["report", "--dir", &d]);
    assert!(report.contains("5 round(s), 25 event(s) logged"));

    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert_eq!(raw.lines().count(), 25);
    assert!(raw.contains("\"kind\":\"needs_declared\""));
    assert!(raw.contains("\"kind\":\"agent_response\""));

    let analysis = run(bin, &["analyze", "--dir", &d]);
    assert!(analysis.contains("ANALYSIS"));
    assert!(analysis.contains("Per model:"));
    assert!(analysis.contains("local-alpha"));
    assert!(analysis.contains("Functions ever requested"));
    assert!(analysis.contains("Findings:"));

    let log: PathBuf = Path::new(&dir).join("events.jsonl");
    assert!(fs::metadata(log).unwrap().len() > 0);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cli_help_and_manual_test_fixture_work() {
    let dir = lab_dir("manual");
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();

    let help = run(bin, &["help"]);
    assert!(help.contains("MANDATORY MEASUREMENT LOOP"));
    assert!(help.contains("test-new"));
    assert!(help.contains("SEPARATE CONVERSATIONS"));
    assert!(help.contains("AI REVIEW PROTOCOL"));

    let made = run(bin, &["test-new", "--dir", &d, "--name", "manual-case"]);
    assert!(made.contains("fixture ready"));
    let list = run(bin, &["test-list", "--dir", &d]);
    assert!(list.contains("manual-case"));

    let case = dir.join("tests").join("manual-case");
    fs::write(case.join("probe.txt"), "NEED|triple|fn(x: i64) -> i64|x * 3|triple\n").unwrap();
    fs::write(case.join("answer.txt"), "answer: triple(2) = 6\n").unwrap();
    fs::write(case.join("task.txt"), "triple the number 2\n").unwrap();

    run(bin, &["init", "--dir", &d]);
    let out = run(
        bin,
        &["test-run", "--dir", &d, "--name", "manual-case", "--tag", "before"],
    );
    assert!(out.contains("triple"));
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert!(raw.contains("\"tag\":\"before\""));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cli_manual_multi_step_fixture_replays_automatically() {
    let dir = lab_dir("multi-fixture");
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();

    run(bin, &["init", "--dir", &d]);
    run(
        bin,
        &["test-new", "--dir", &d, "--name", "long", "--steps", "3"],
    );
    let case = dir.join("tests").join("long");
    fs::write(case.join("task.txt"), "finish the report\n").unwrap();
    fs::write(case.join("step-1.txt"), "ASK|what number should I use?\n").unwrap();
    fs::write(case.join("step-2.txt"), "still working on it\n").unwrap();
    fs::write(
        case.join("step-3.txt"),
        "NEED|add|fn() -> i64|1|sum\nDONE|report finished\n",
    )
    .unwrap();
    fs::write(case.join("answers.txt"), "use 5\n").unwrap();

    let out = run(bin, &["test-multi", "--dir", &d, "--name", "long", "--tag", "before"]);
    assert!(out.contains("test-multi done"));
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert_eq!(
        raw.lines()
            .filter(|line| line.contains("\"kind\":\"task_step\""))
            .count(),
        3
    );
    assert!(raw.contains("\"kind\":\"task_question\""));
    assert!(raw.contains("\"kind\":\"task_answer\""));
    assert!(raw.contains("\"answer\":\"use 5\""));
    assert!(raw.contains("\"kind\":\"task_completed\""));
    assert!(raw.contains("\"summary\":\"report finished\""));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cli_docks_two_models_one_after_another_and_state_carries_over() {
    let dir = lab_dir("two-models");
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();

    let write_responses = |name: &str, need: &str, answer: &str| -> (PathBuf, PathBuf) {
        let probe = dir.join(format!("{}-probe.txt", name));
        let reply = dir.join(format!("{}-answer.txt", name));
        fs::write(&probe, format!("{}\n", need)).unwrap();
        fs::write(&reply, format!("{}\n", answer)).unwrap();
        (probe, reply)
    };
    let (p1, a1) = write_responses("a", "NEED|add|fn(a: i64, b: i64) -> i64|a + b|sum", "A says 5");
    let (p2, a2) = write_responses(
        "b",
        "NEED|shout|fn(s: &str) -> String|s.to_uppercase()|uppercase",
        "B says HI",
    );

    run(bin, &["init", "--dir", &d]);
    for (model, probe, answer) in [("local-a", &p1, &a1), ("local-b", &p2, &a2)] {
        let out = run(
            bin,
            &[
                "run",
                "--dir",
                &d,
                "--prompt",
                "do the task",
                "--model",
                model,
                "--probe",
                probe.to_str().unwrap(),
                "--answer",
                answer.to_str().unwrap(),
            ],
        );
        assert!(out.contains(model));
    }

    // The second model was shown the function the first model created.
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    let beta_start = raw
        .lines()
        .find(|l| l.contains("\"model\":\"local-b\"") && l.contains("\"kind\":\"round_start\""))
        .expect("model B start event");
    assert!(beta_start.contains("add"), "B did not see A's function");

    let analysis = run(bin, &["analyze", "--dir", &d]);
    assert!(analysis.contains("local-a"));
    assert!(analysis.contains("local-b"));
    assert!(analysis.contains("Functions ever requested (2): add, shout"));

    let summary = run(bin, &["report", "--dir", &d]);
    assert!(summary.contains("2 round(s), 10 event(s) logged"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cli_run_accepts_custom_task_and_external_responses() {
    let dir = lab_dir("run");
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();

    let probe = dir.join("probe.txt");
    let answer = dir.join("answer.txt");
    fs::write(&probe, "NEED|double|fn(x: i64) -> i64|x * 2|double a number\n").unwrap();
    fs::write(&answer, "answer: double(4) = 8\n").unwrap();

    run(bin, &["init", "--dir", &d]);
    let out = run(
        bin,
        &[
            "run",
            "--dir",
            &d,
            "--prompt",
            "double the number 4",
            "--model",
            "local-beta",
            "--probe",
            probe.to_str().unwrap(),
            "--answer",
            answer.to_str().unwrap(),
        ],
    );
    assert!(out.contains("local-beta"));
    assert!(out.contains("ad-hoc"));
    assert!(out.contains("double"));

    let report = run(bin, &["report", "--dir", &d]);
    assert!(report.contains("1 round(s), 5 event(s) logged"));
    fs::remove_dir_all(&dir).unwrap();
}
