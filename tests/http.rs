//! Real HTTP transport: a local stand-in serves Ollama-shaped JSON so the
//! adapter, sweep and blind review are exercised over actual sockets.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use harness_lab::http::{Api, HttpAdapter};
use harness_lab::model::{ModelAdapter, TaskBrief};

fn run(bin: &str, args: &[&str]) -> String {
    let output = Command::new(bin)
        .args(args)
        .output()
        .expect("failed to run harness-lab");
    assert!(
        output.status.success(),
        "command failed: {:?}\nstderr: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn run_with_stdin(bin: &str, args: &[&str], input: &str) -> String {
    use std::process::Stdio;
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn harness-lab");
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes()).expect("write stdin");
    }
    let output = child.wait_with_output().expect("wait harness-lab");
    assert!(
        output.status.success(),
        "command failed: {:?}\nstderr: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn json_escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

struct Mock {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn start_mock() -> Mock {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let turns: Arc<Mutex<std::collections::HashMap<String, usize>>> = Arc::new(Mutex::new(std::collections::HashMap::new()));
    let turns_for_thread = turns.clone();
    let handle = thread::spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let mut buffer = vec![0u8; 16384];
                    let count = stream.read(&mut buffer).unwrap_or(0);
                    let request = String::from_utf8_lossy(&buffer[..count]).to_string();
                    let model = if request.contains("\"model\":\"alpha\"") {
                        "alpha"
                    } else if request.contains("\"model\":\"beta\"") {
                        "beta"
                    } else {
                        "judge"
                    };
                    let content = if request.contains("You are reviewing") {
                        "VERDICT|revise|answer is thin\n\
                         SCORE|6|correct but no explanation\n\
                         CONFIDENCE|80\n\
                         NEED|comparison helper|the task needs a comparison\n\
                         DEFECT|no explanation|show steps|minor\n\
                         STRENGTH|correct sum|answer says 5\n\
                         RISK|no compile check|add a build gate\n\
                         EVIDENCE|blind_response.raw"
                    } else if request.contains("Your previous reply did not declare")
                        && request.contains("NEVER-FINISH")
                    {
                        let count = {
                            let mut map = turns_for_thread.lock().unwrap();
                            let entry = map.entry(format!("{}-never", model)).or_insert(0);
                            *entry += 1;
                            *entry
                        };
                        // Still undeclared, but unique, so neither the repair
                        // loop nor the repeated-reply fallback ends the task.
                        &format!("value {}", count) as &str
                    } else if request.contains("Your previous reply did not declare") {
                        "NEED|add|fn() -> i64|5|sum"
                    } else if request.contains("TOOL-FILL") {
                        "CALL reverse_text"
                    } else if request.contains("TOOL-HINT") {
                        "CALL|double_list|1, 2, 3"
                    } else if request.contains("TOOL-CALL") {
                        "CALL|add|2 and 3"
                    } else if request.contains("You are working on this task")
                        && request.contains("NEVER-FINISH")
                    {
                        let count = {
                            let mut map = turns_for_thread.lock().unwrap();
                            let entry = map.entry(format!("{}-never", model)).or_insert(0);
                            *entry += 1;
                            *entry
                        };
                        // Unique, wrong-but-declared answers: no repeat for the
                        // stall fallback, no DONE for the normal completion, and
                        // no repair prompt for an evasive reply.
                        &format!("answer: value {}", count) as &str
                    } else if request.contains("You are working on this task") {
                        let count = {
                            let mut map = turns_for_thread.lock().unwrap();
                            let entry = map.entry(model.to_string()).or_insert(0);
                            *entry += 1;
                            *entry
                        };
                        if count == 1 {
                            "ASK|what value should I use?"
                        } else if count < 3 {
                            "still working on the long task = 1"
                        } else {
                            "NEED|add|fn() -> i64|5|sum\nDONE|all parts finished = 5"
                        }
                    } else if request.contains("Phase: probe") {
                        if request.contains("retry-me") {
                            "I think about the task without declaring anything = 0"
                        } else if model == "alpha" {
                            if request.contains("add two integers") {
                                "NEED|add|fn(a: i64, b: i64) -> i64|a + b|sum"
                            } else {
                                "NEED|format_result|fn() -> String|String::new()|format"
                            }
                        } else if request.contains("add two integers") {
                            "NEED|add|fn() -> i64|5|sum"
                        } else {
                            "NEED|reverse|fn() -> String|String::new()|reverse"
                        }
                    } else if request.contains("NEVER-FINISH") {
                        let count = {
                            let mut map = turns_for_thread.lock().unwrap();
                            let entry = map.entry(format!("{}-never", model)).or_insert(0);
                            *entry += 1;
                            *entry
                        };
                        // Unique and undeclared: the recovery turn keeps
                        // changing, so the session runs to the step budget.
                        &format!("value {}", count) as &str
                    } else {
                        "answer: done = 5"
                    };
                    let body = format!(
                        "{{\"model\":\"{}\",\"response\":\"{}\",\"done\":true}}",
                        model,
                        json_escape(content)
                    );
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(reply.as_bytes());
                }
                Err(ref error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(_) => break,
            }
        }
    });
    Mock {
        port,
        stop,
        handle: Some(handle),
    }
}

#[test]
fn http_adapter_calls_a_real_socket_in_both_phases() {
    let mock = start_mock();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    let adapter = HttpAdapter::new("alpha", &endpoint, Api::Ollama, 5).unwrap();
    let mut brief = TaskBrief {
        task_id: "sum-pair".into(),
        prompt: "add two integers and report the sum".into(),
        available_functions: Vec::new(),
        phase: "probe".into(),
        tag: "before".into(),
        conversation: "c1".into(),
        step: 0,
        steps_total: 0,
    };
    let probe = adapter.respond(&brief).unwrap();
    assert!(probe.raw.starts_with("NEED|add|"), "got: {}", probe.raw);

    brief.phase = "answer".into();
    brief.available_functions = vec!["add".into()];
    assert_eq!(adapter.respond(&brief).unwrap().raw, "answer: done = 5");
}

#[test]
fn sweep_docks_two_models_and_benchmark_compares_before_after() {
    let dir = std::env::temp_dir().join(format!("harness-http-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    let tasks = dir.join("tasks.txt");
    fs::write(
        &tasks,
        "sum-pair\tadd two integers and report the sum\tNEED|add|||\tanswer\n\
         format-report\tproduce a labelled report\tNEED|format_result|||\tanswer\n",
    )
    .unwrap();

    run(bin, &["init", "--dir", &d]);
    for tag in ["before", "after"] {
        let output = run(
            bin,
            &[
                "sweep",
                "--dir",
                &d,
                "--endpoint",
                &endpoint,
                "--api",
                "ollama",
                "--models",
                "alpha,beta",
                "--tasks",
                tasks.to_str().unwrap(),
                "--tag",
                tag,
            ],
        );
        assert!(output.contains("sweep done: 2 model(s) x 2 task(s)"));
    }

    let analysis = run(bin, &["analyze", "--dir", &d]);
    assert!(analysis.contains("alpha"));
    assert!(analysis.contains("beta"));
    assert!(analysis.contains("Shared across models (1): add"));

    let benchmark = run(bin, &["benchmark", "--dir", &d]);
    assert!(benchmark.contains("alpha*"));
    assert!(benchmark.contains("beta*"));
    assert!(benchmark.contains("data coverage: real-model arms"));
    assert!(
        !benchmark.contains("alpha before -> after"),
        "fixture legs must not back a headline claim"
    );

    run(bin, &["benchmark", "--dir", &d, "--json", "--write"]);
    let speed_json = fs::read_to_string(dir.join("benchmark.json")).unwrap();
    assert!(
        speed_json.contains("\"leg_kind\":\"fixture\""),
        "fixture arms must be classified"
    );
    assert!(
        speed_json.contains("\"before_after\":[]"),
        "fixture legs must not produce a headline comparison"
    );

    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert_eq!(raw.lines().count(), 40, "2 models x 2 tasks x 2 tags x 5 events");
    for tag in ["before", "after"] {
        assert!(raw.contains(&format!("\"tag\":\"{}\"", tag)));
    }
    fs::remove_dir_all(&dir).unwrap();
}

fn field(line: &str, key: &str) -> String {
    let needle = format!("\"{}\":\"", key);
    if let Some(index) = line.find(&needle) {
        let rest = &line[index + needle.len()..];
        if let Some(end) = rest.find('"') {
            return rest[..end].to_string();
        }
    }
    String::new()
}

#[test]
fn multi_task_keeps_one_conversation_until_the_agent_reports_done() {
    let dir = std::env::temp_dir().join(format!("harness-multi-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);

    let answers = dir.join("answers.txt");
    fs::write(&answers, "use the value 5\n").unwrap();
    run(bin, &["init", "--dir", &d]);
    let answers_arg = answers.to_string_lossy().to_string();
    let out = run(
        bin,
        &[
            "multi",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--models",
            "alpha",
            "--task",
            "sum-pair",
            "--analyzer-model",
            "judge",
            "--analyzer-endpoint",
            &endpoint,
            "--answers",
            &answers_arg,
            "--max-steps",
            "6",
        ],
    );
    assert!(out.contains("task done"), "agent never reported DONE: {}", out);

    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    let steps: Vec<&str> = raw.lines().filter(|line| line.contains("\"kind\":\"task_step\"")).collect();
    assert!(steps.len() >= 2, "multiple turns in one conversation");
    let conversations: std::collections::BTreeSet<String> =
        steps.iter().map(|line| field(line, "conversation")).collect();
    assert_eq!(conversations.len(), 1, "all turns must share one conversation");
    assert!(steps[0].contains("\"step\":1"));
    assert!(steps[0].contains("You are working on this task"));

    assert!(raw.contains("\"kind\":\"task_completed\""));
    assert!(raw.contains("\"summary\":\"all parts finished = 5\""));
    assert!(raw.contains("\"added\":[\"add\"]"));
    assert!(raw.contains("\"kind\":\"ai_analysis\""));
    let judge_line = raw
        .lines()
        .find(|line| line.contains("\"kind\":\"ai_analysis\""))
        .unwrap();
    assert_ne!(field(judge_line, "conversation"), field(steps[0], "conversation"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn missing_protocol_triggers_one_retry_and_is_logged() {
    let dir = std::env::temp_dir().join(format!("harness-retry-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    let tasks = dir.join("tasks.txt");
    fs::write(&tasks, "retry-case\tretry-me task\tNEED|add|||\tanswer\n").unwrap();

    run(bin, &["init", "--dir", &d]);
    let tasks_arg = tasks.to_string_lossy().to_string();
    let out = run(
        bin,
        &[
            "run",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--model",
            "alpha",
            "--models",
            "alpha",
            "--task",
            "retry-case",
            "--tasks",
            &tasks_arg,
        ],
    );
    assert!(out.contains("add"), "{}", out);
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert!(raw.contains("\"kind\":\"protocol_retry\""), "{}", raw);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn judge_command_delegates_review_to_another_agent() {
    let dir = std::env::temp_dir().join(format!("harness-judge-cmd-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    let answers = dir.join("answers.txt");
    fs::write(&answers, "use 5\n").unwrap();

    run(bin, &["init", "--dir", &d]);
    let command = format!(
        "python {}",
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/support/judge.py")
            .display()
    );
    let answers_arg = answers.to_string_lossy().to_string();
    let out = run(
        bin,
        &[
            "multi",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--models",
            "alpha",
            "--task",
            "sum-pair",
            "--answers",
            &answers_arg,
            "--judge-command",
            &command,
            "--max-steps",
            "6",
        ],
    );
    assert!(out.contains("task done"), "{}", out);
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert!(raw.contains("\"verdict\":\"accept\""));
    assert!(raw.contains("\"need_capability\":[\"formatter\"]"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn conversation_bridge_answers_questions_and_judges_by_default() {
    let dir = std::env::temp_dir().join(format!("harness-bridge-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    run(bin, &["init", "--dir", &d]);
    let input = concat!(
        "{\"type\":\"answer\",\"text\":\"use 5\"}\n",
        "{\"type\":\"review\",\"text\":\"VERDICT|accept|bridge judged it\\nSCORE|8|fine\\n\"}\n"
    );
    let out = run_with_stdin(
        bin,
        &[
            "multi",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--models",
            "alpha",
            "--task",
            "sum-pair",
            "--max-steps",
            "6",
        ],
        input,
    );
    assert!(out.contains("task done"), "{}", out);
    assert!(out.contains("\"type\":\"review_request\""), "{}", out);
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert!(raw.contains("\"kind\":\"ai_analysis\""));
    assert!(raw.contains("\"verdict\":\"accept\""));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn blind_mode_reviews_the_answer_with_ai_and_the_article_reports_it() {
    let dir = std::env::temp_dir().join(format!("harness-blind-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);

    run(bin, &["init", "--dir", &d]);
    let output = run(
        bin,
        &[
            "blind",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--models",
            "alpha",
            "--analyzer-model",
            "judge",
            "--prompt",
            "add two integers and report the sum",
        ],
    );
    assert!(output.contains("verdict Some(\"revise\")"));

    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert!(raw.contains("\"kind\":\"blind_start\""));
    assert!(raw.contains("\"kind\":\"blind_response\""));
    assert!(raw.contains("\"kind\":\"ai_analysis\""));
    assert!(raw.contains("\"verdict\":\"revise\""));
    assert!(raw.contains("\"need_capability\":[\"comparison helper\"]"));

    let analysis = run(bin, &["analyze", "--dir", &d]);
    assert!(analysis.contains("AI review of blind responses"));
    assert!(analysis.contains("ADD comparison helper"));
    assert!(analysis.contains("DEFECT [minor]"));

    let article_path = dir.join("article.md");
    run(
        bin,
        &[
            "article",
            "--dir",
            &d,
            "--out",
            article_path.to_str().unwrap(),
        ],
    );
    let article = fs::read_to_string(&article_path).unwrap();
    assert!(article.contains("AI review of blind responses"));
    assert!(article.contains("RISK no compile check"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn multi_honours_a_prompt_override_for_a_known_task_id() {
    let dir = std::env::temp_dir().join(format!("harness-multi-prompt-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    let answers = dir.join("answers.txt");
    fs::write(&answers, "use the value 5\n").unwrap();
    run(bin, &["init", "--dir", &d]);
    let answers_arg = answers.to_string_lossy().to_string();
    let out = run(
        bin,
        &[
            "multi",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--models",
            "alpha",
            "--task",
            "sum-pair",
            "--prompt",
            "sum-pair\nEnd with one labelled result line: sum: 5.",
            "--analyzer-model",
            "judge",
            "--analyzer-endpoint",
            &endpoint,
            "--answers",
            &answers_arg,
            "--max-steps",
            "6",
        ],
    );
    assert!(out.contains("task done"), "agent never reported DONE: {}", out);
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    let first = raw
        .lines()
        .find(|line| line.contains("\"kind\":\"task_step\""))
        .expect("a task step");
    assert!(
        first.contains("End with one labelled result line"),
        "prompt override did not reach the model: {}",
        first
    );
    assert!(first.contains("\"task_id\":\"sum-pair\""), "{}", first);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn multi_refuses_a_completion_that_fails_verification() {
    let dir = std::env::temp_dir().join(format!("harness-verify-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    let tasks = dir.join("tasks.txt");
    fs::write(
        &tasks,
        "count-vowels\tcount the vowels in the word \"harness\" and report the count\tNEED|count_vowels|fn(s: &str) -> usize|s.chars().filter(|c| \"aeiou\".contains(*c)).count()|count vowels\tanswer: count_vowels(\"harness\") = 2\n",
    )
    .unwrap();
    let answers = dir.join("answers.txt");
    fs::write(&answers, "use the value 5\n").unwrap();
    run(bin, &["init", "--dir", &d]);
    let tasks_arg = tasks.to_string_lossy().to_string();
    let answers_arg = answers.to_string_lossy().to_string();
    let out = run(
        bin,
        &[
            "multi",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--models",
            "alpha",
            "--tasks",
            &tasks_arg,
            "--task",
            "count-vowels",
            "--analyzer-model",
            "judge",
            "--analyzer-endpoint",
            &endpoint,
            "--answers",
            &answers_arg,
            "--max-steps",
            "6",
        ],
    );
    assert!(out.contains("task done"), "task never finished: {}", out);
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert!(raw.contains("\"kind\":\"verification_failed\""), "{}", raw);
    assert!(
        raw.contains("\"observed\":\"all parts finished = 5\""),
        "{}",
        raw
    );
    assert!(raw.contains("\"expected\":\"2\""), "{}", raw);
    assert!(raw.contains("\"completion_source\":\"verifier_fallback\""), "{}", raw);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_single_line_hint_completes_the_task_through_a_tool() {
    let dir = std::env::temp_dir().join(format!("harness-hint-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    let tasks = dir.join("tasks.txt");
    fs::write(
        &tasks,
        "double-list	TOOL-HINT double each integer in [1, 2, 3] and report the list	NEED|double_list|fn(xs: &[i64]) -> Vec<i64>|xs.iter().map(|x| x * 2).collect()|double a list	answer: double_list(&[1, 2, 3]) = [2, 4, 6]
",
    )
    .unwrap();
    run(bin, &["init", "--dir", &d]);
    let tasks_arg = tasks.to_string_lossy().to_string();
    let out = run(
        bin,
        &[
            "multi",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--models",
            "alpha",
            "--tasks",
            &tasks_arg,
            "--task",
            "double-list",
            "--judge-command",
            "cmd /c echo.",
            "--tool-hint",
            "--max-steps",
            "3",
        ],
    );
    assert!(out.contains("task done"), "task never finished: {}", out);
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert!(raw.contains("\"result\":\"[2, 4, 6]\""), "{}", raw);
    assert!(
        raw.contains("\"completion_source\":\"model_tool_call\""),
        "{}",
        raw
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_named_tool_with_a_missing_argument_is_filled_from_the_task() {
    let dir = std::env::temp_dir().join(format!("harness-fill-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    let tasks = dir.join("tasks.txt");
    fs::write(
        &tasks,
        "reverse-text	TOOL-FILL reverse the word \"harness\" and report the reversed word	NEED|reverse_text|fn(s: &str) -> String|s.chars().rev().collect()|reverse a string	answer: reverse_text(\"harness\") = ssenrah
",
    )
    .unwrap();
    run(bin, &["init", "--dir", &d]);
    let tasks_arg = tasks.to_string_lossy().to_string();
    let out = run(
        bin,
        &[
            "multi",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--models",
            "alpha",
            "--tasks",
            &tasks_arg,
            "--task",
            "reverse-text",
            "--judge-command",
            "cmd /c echo.",
            "--tool-hint",
            "--max-steps",
            "3",
        ],
    );
    assert!(out.contains("task done"), "task never finished: {}", out);
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert!(raw.contains("\"result\":\"ssenrah\""), "{}", raw);
    assert!(raw.contains("\"arg_source\":\"task\""), "{}", raw);
    assert!(
        raw.contains("\"completion_source\":\"model_tool_call\""),
        "{}",
        raw
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_tool_call_completes_the_task_with_a_verified_result() {
    let dir = std::env::temp_dir().join(format!("harness-tools-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    let tasks = dir.join("tasks.txt");
    fs::write(
        &tasks,
        "sum-pair	TOOL-CALL add two integers and report the sum of 2 and 3	NEED|add|fn(a: i64, b: i64) -> i64|a + b|add two integers	answer: add(2, 3) = 5
",
    )
    .unwrap();
    run(bin, &["init", "--dir", &d]);
    let tasks_arg = tasks.to_string_lossy().to_string();
    let out = run(
        bin,
        &[
            "multi",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--models",
            "alpha",
            "--tasks",
            &tasks_arg,
            "--task",
            "sum-pair",
            "--judge-command",
            "cmd /c echo.",
            "--tools",
            "--max-steps",
            "3",
        ],
    );
    assert!(out.contains("task done"), "task never finished: {}", out);
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert!(raw.contains("\"kind\":\"tool_call\""), "{}", raw);
    assert!(raw.contains("\"name\":\"add\""), "{}", raw);
    assert!(raw.contains("\"result\":\"5\""), "{}", raw);
    assert!(
        raw.contains("\"completion_source\":\"model_tool_call\""),
        "{}",
        raw
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn exhausted_budget_still_completes_with_a_labelled_fallback() {
    let dir = std::env::temp_dir().join(format!("harness-exhaust-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    let tasks = dir.join("tasks.txt");
    fs::write(
        &tasks,
        "count-vowels	NEVER-FINISH count the vowels in \"harness\" and report the count	NEED|count_vowels|fn(s: &str) -> usize|s.chars().filter(|c| \"aeiou\".contains(*c)).count()|count vowels	answer: count_vowels(\"harness\") = 2
",
    )
    .unwrap();
    run(bin, &["init", "--dir", &d]);
    let tasks_arg = tasks.to_string_lossy().to_string();
    let out = run(
        bin,
        &[
            "multi",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--models",
            "alpha",
            "--tasks",
            &tasks_arg,
            "--task",
            "count-vowels",
            "--judge-command",
            "cmd /c echo.",
            "--max-steps",
            "3",
        ],
    );
    assert!(out.contains("task done"), "task never finished: {}", out);
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    assert!(raw.contains("\"kind\":\"task_incomplete\""), "{}", raw);
    assert!(
        raw.contains("step budget exhausted"),
        "{}",
        raw
    );
    assert!(
        raw.contains("\"completion_source\":\"verifier_fallback\""),
        "{}",
        raw
    );
    assert!(raw.contains("\"kind\":\"task_completed\""), "{}", raw);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn repeat_runs_the_task_in_fresh_conversations_under_one_tag() {
    let dir = std::env::temp_dir().join(format!("harness-repeat-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mock = start_mock();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();
    let endpoint = format!("http://127.0.0.1:{}", mock.port);
    let answers = dir.join("answers.txt");
    fs::write(&answers, "use the value 5\n").unwrap();
    run(bin, &["init", "--dir", &d]);
    let answers_arg = answers.to_string_lossy().to_string();
    let out = run(
        bin,
        &[
            "repeat",
            "--dir",
            &d,
            "--endpoint",
            &endpoint,
            "--api",
            "ollama",
            "--models",
            "alpha",
            "--task",
            "sum-pair",
            "--repeats",
            "2",
            "--analyzer-model",
            "judge",
            "--analyzer-endpoint",
            &endpoint,
            "--answers",
            &answers_arg,
            "--max-steps",
            "6",
            "--tag",
            "trial",
        ],
    );
    assert!(out.contains("repeat done: 2 x sum-pair"), "{}", out);
    let raw = run(bin, &["report", "--dir", &d, "--json"]);
    let conversations: std::collections::BTreeSet<String> = raw
        .lines()
        .filter(|line| line.contains("\"kind\":\"task_step\""))
        .map(|line| field(line, "conversation"))
        .collect();
    assert_eq!(conversations.len(), 2, "each repeat needs its own conversation");
    let bench = run(bin, &["benchmark", "--dir", &d, "--json"]);
    // The mock finishes the first trial in 3 turns and the second in 1, so
    // both trials land in one tag arm with four step-level rounds.
    assert!(bench.contains("\"rounds\":4"), "{}", bench);
    assert!(
        bench.contains("\"timing_samples\":2"),
        "variance must aggregate the two trials, not the four steps: {}",
        bench
    );
    fs::remove_dir_all(&dir).unwrap();
}





