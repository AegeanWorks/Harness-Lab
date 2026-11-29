//! The live judge is a process, not a pre-staged review file: its protocol
//! reply must change when the brief changes.

use std::io::Write;
use std::process::{Command, Stdio};

fn ask(prompt: &str) -> String {
    let root = env!("CARGO_MANIFEST_DIR");
    // Keep brief-derived tests independent of defects in the canonical log.
    let empty = std::env::temp_dir().join(format!("hl-judge-empty-{}.jsonl", std::process::id()));
    let _ = std::fs::write(&empty, "");
    let mut child = Command::new("python")
        .arg(format!("{}/tests/support/live_judge.py", root))
        .env("HARNESS_EVENTS", &empty)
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
    #[test]
    fn judge_picks_a_capability_absent_from_the_inventory() {
        let inventory = "add, filter_evens, format_result, max_of_two, sum_pair, sum_three, triple_value, label_result, square_value, uppercase";
        let brief = |inv: &str| {
            format!("COLD START\nHarness inventory: {}\nTask: add two integers\nAgent answer:\nAgent: DONE|sum is 5\nEvidence-backed draft", inv)
        };
        let need_name = |text: &str| -> String {
            text.lines()
                .find(|line| line.starts_with("NEED|"))
                .and_then(|line| line.split('|').nth(1))
                .unwrap_or("")
                .to_string()
        };
        let first = need_name(&ask(&brief(inventory)));
        assert!(!first.is_empty());
        assert!(!inventory.contains(&first), "{} is already in the inventory", first);
        let extended = format!("{}, {}", inventory, first);
        let second = need_name(&ask(&brief(&extended)));
        assert_ne!(first, second, "each cycle must grow capability");
        assert!(!extended.contains(&second));
    }


fn ask_with_events(prompt: &str, events_path: &str) -> String {
    let root = env!("CARGO_MANIFEST_DIR");
    let mut child = Command::new("python")
        .arg(format!("{}/tests/support/live_judge.py", root))
        .env("HARNESS_EVENTS", events_path)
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
fn judge_derives_a_capability_from_a_logged_defect() {
    let dir = std::env::temp_dir().join(format!("hl-judge-defect-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let events = dir.join("events.jsonl");
    std::fs::write(
        &events,
        "{\"kind\":\"ai_analysis\",\"payload\":{\"defect_observed\":[\"max-of-two returns 11\"],\"defect_severity\":[\"major\"]}}\n",
    )
    .unwrap();
    let brief = "COLD START\nHarness inventory: add, uppercase\nTask: return the larger of 7 and 4\nAgent answer:\nAgent: DONE|larger is 11\nEvidence-backed draft\n";
    let review = ask_with_events(brief, events.to_str().unwrap());
    assert!(review.contains("NEED|max_of_two|"), "{}", review);
    let _ = std::fs::remove_dir_all(&dir);
}
    #[test]
    fn judge_maps_echo_defect_to_a_new_capability() {
        let dir = std::env::temp_dir().join(format!("hl-judge-echo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let events = dir.join("events.jsonl");
        std::fs::write(
            &events,
            "{\"kind\":\"ai_analysis\",\"payload\":{\"defect_observed\":[\"echoed task\"]}}\n",
        )
        .unwrap();
        let brief = "COLD START\nHarness inventory: add, max_of_two\nTask: add two integers\nAgent answer:\nAgent: DONE|task\nEvidence-backed draft\n";
        let review = ask_with_events(brief, events.to_str().unwrap());
        assert!(review.contains("NEED|labelled_answer|"), "{}", review);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn judge_finds_defects_beyond_a_short_tail() {
        let dir = std::env::temp_dir().join(format!("hl-judge-tail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let events = dir.join("events.jsonl");
        let mut text = String::from("{\"kind\":\"ai_analysis\",\"payload\":{\"defect_observed\":[\"echoed task\"]}}\n");
        for _ in 0..250 {
            text.push_str("{\"kind\":\"round_start\"}\n");
        }
        std::fs::write(&events, text).unwrap();
        let brief = "COLD START\nHarness inventory: add, max_of_two\nTask: add two integers\nAgent answer:\nAgent: DONE|task\nEvidence-backed draft\n";
        let review = ask_with_events(brief, events.to_str().unwrap());
        assert!(review.contains("NEED|labelled_answer|"), "{}", review);
        let _ = std::fs::remove_dir_all(&dir);
    }

