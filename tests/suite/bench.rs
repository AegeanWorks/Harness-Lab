//! Benchmark artifacts and article generation through the CLI.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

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

#[test]
fn benchmark_writes_json_and_article_uses_measured_numbers() {
    let dir = std::env::temp_dir().join(format!("harness-lab-bench-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let bin = env!("CARGO_BIN_EXE_harness-lab");
    let d = dir.to_string_lossy().to_string();

    run(bin, &["init", "--dir", &d]);
    run(bin, &["demo", "--dir", &d, "--model", "local-bench"]);

    let table = run(bin, &["benchmark", "--dir", &d]);
    assert!(table.contains("BENCHMARK"));
    assert!(table.contains("local-bench"));
    assert!(table.contains("added"));

    run(bin, &["benchmark", "--dir", &d, "--json", "--write"]);
    let json_path: PathBuf = dir.join("benchmark.json");
    let json = fs::read_to_string(&json_path).expect("benchmark.json");
    assert!(json.contains("\"model\":\"local-bench\""));
    assert!(json.contains("\"median_ms\""));

    let article_path: PathBuf = dir.join("article.md");
    run(
        bin,
        &[
            "article",
            "--dir",
            &d,
            "--out",
            article_path.to_str().unwrap(),
            "--title",
            "Evolving harness notes",
        ],
    );
    let article = fs::read_to_string(&article_path).expect("article.md");
    assert!(article.starts_with("# Evolving harness notes"));
    assert!(article.contains("| Model | Rounds | Functions added |"));
    assert!(article.contains("local-bench"));
    assert!(article.contains("sum-pair"));

    fs::remove_dir_all(&dir).unwrap();
}
