//! The live judge is a pure function of the cold-start brief: no log file,
//! environment or pre-staged review is read.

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

fn need_name(text: &str) -> String {
    text.lines()
        .find(|line| line.starts_with("NEED|"))
        .and_then(|line| line.split('|').nth(1))
        .unwrap_or("")
        .to_string()
}

#[test]
fn judge_review_is_derived_from_the_brief() {
    let first = ask("COLD START\nHarness inventory: add, uppercase\nTask: add two integers\nAgent answer:\nAgent: DONE|sum is 5\nEvidence-backed draft");
    assert!(first.starts_with("VERDICT|"), "{}", first);
    assert!(first.contains("CONFIDENCE|"));
    assert_eq!(need_name(&first), "sum_pair");

    let second = ask("COLD START\nHarness inventory: add, uppercase, sum_pair\nTask: add two integers\nAgent answer:\nAgent: sum = 5\nEvidence-backed draft");
    assert_eq!(need_name(&second), "label_result");
    assert_ne!(first, second, "a static review file would be identical");
}

#[test]
fn judge_picks_a_capability_absent_from_the_inventory() {
    let inventory = "add, filter_evens, format_result, max_of_two, sum_pair, sum_three, triple_value, label_result, square_value, uppercase";
    let brief = |inv: &str| {
        format!("COLD START\nHarness inventory: {}\nTask: add two integers\nAgent answer:\nAgent: DONE|sum is 5\nEvidence-backed draft", inv)
    };
    let first = need_name(&ask(&brief(inventory)));
    assert!(!first.is_empty());
    assert!(!inventory.contains(&first), "{} is already in the inventory", first);
    let extended = format!("{}, {}", inventory, first);
    let second = need_name(&ask(&brief(&extended)));
    assert_ne!(first, second, "each cycle must grow capability");
    assert!(!extended.contains(&second));
}

#[test]
fn judge_emits_no_fake_capability_when_contracts_are_exhausted() {
    let brief = "COLD START\nHarness inventory: add, uppercase, sum_pair, label_result, square_value, double_value, abs_value, count_chars, max_of_two, filter_evens\nTask: add two integers\nAgent answer:\nAgent: DONE|sum is 5\nEvidence-backed draft";
    let review = ask(brief);
    assert!(!review.lines().any(|line| line.starts_with("NEED|")), "{}", review);
}

#[test]
fn judge_derives_capability_from_a_defect_in_the_brief() {
    let brief = "COLD START\nHarness inventory: add, uppercase\nTask: return larger of 7 and 4\nAgent answer:\nAgent: DONE|larger is 11\nEvidence-backed draft\nDEFECT|max-of-two returns 8 instead of 7|larger value|major";
    let review = ask(brief);
    assert!(review.contains("NEED|max_of_two|"), "{}", review);
}

#[test]
fn judge_maps_echo_defect_to_a_new_capability() {
    let brief = "COLD START\nHarness inventory: add, max_of_two\nTask: add two integers\nAgent answer:\nAgent: DONE|task\nEvidence-backed draft\nDEFECT|echoed task|labelled result|major";
    let review = ask(brief);
    assert!(review.contains("NEED|labelled_answer|"), "{}", review);
}
