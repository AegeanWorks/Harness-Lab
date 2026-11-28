//! The live judge is a process, not a pre-staged review file: its protocol
//! reply must change when the brief changes.

use std::io::Write;
use std::process::{Command, Stdio};

fn ask(prompt: &str) -> String {
    let root = env!("CARGO_MANIFEST_DIR");
    let mut child = Command::new("python")
        .arg(format!("{}/tests/support/live_judge.py", root))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("python judge process");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(prompt.as_bytes())
        .expect("write prompt");
    let output = child.wait_with_output().expect("judge output");
    assert!(output.status.success());
    String::from_utf8(output.stdout).expect("utf-8 review")
}

#[test]
fn judge_review_is_derived_from_the_brief() {
    let first = ask("COLD START\nHarness inventory: add, uppercase\nTask: add two integers\nAgent answer:\nAgent: DONE|sum is 5\nEvidence-backed draft");
    assert!(first.starts_with("VERDICT|"), "{}", first);
    assert!(first.contains("CONFIDENCE|"));
    assert!(first.contains("NEED|sum_pair|fn(a: i64, b: i64) -> i64|a + b|"));

    let second = ask("COLD START\nHarness inventory: add, uppercase, sum_pair\nTask: add two integers\nAgent answer:\nAgent: sum = 5\nEvidence-backed draft");
    assert!(second.starts_with("VERDICT|"), "{}", second);
    assert!(!second.contains("NEED|sum_pair|"), "inventory already has it");
    assert!(second.contains("NEED|label_result|"), "{}", second);
    assert_ne!(first, second, "a static review file would be identical");
}
