//! Regression tests for the review repairs applied to `tools.rs` and `tasks.rs`
//! (reforge run-1 stage 2): each test pins behaviour a review finding changed.

use harness_lab::tasks::expected_answer;
use harness_lab::tools::{call, mentions_tool, task_call};

#[test]
fn clamp_refuses_two_arguments_and_keeps_three() {
    assert_eq!(call("clamp_value", "12"), Some("10".to_string()));
    assert_eq!(call("clamp_value", "12, 0, 10"), Some("10".to_string()));
    assert_eq!(call("clamp_value", "5, 10"), None);
}

#[test]
fn sort_asc_keeps_duplicate_values() {
    assert_eq!(call("sort_asc", "3, 1, 3"), Some("[1, 3, 3]".to_string()));
}

#[test]
fn largest_word_drops_trailing_punctuation() {
    assert_eq!(call("largest_word", "aa bbbb."), Some("bbbb".to_string()));
    assert_eq!(call("largest_word", "aa bb"), Some("aa".to_string()));
}

#[test]
fn sum_digits_reads_digits_from_the_whole_argument() {
    assert_eq!(call("sum_digits", "9 8 7 6"), Some("30".to_string()));
}

#[test]
fn repeat_word_refuses_an_unbounded_count() {
    assert_eq!(call("repeat_word", "ab, 5000"), None);
    assert_eq!(call("repeat_word", "ab, 3"), Some("ababab".to_string()));
}

#[test]
fn mentions_tool_ignores_the_name_case() {
    assert!(mentions_tool("CALL|Trim_Space| hi ", "Trim_Space"));
    assert!(mentions_tool("call trim_space hi", "trim_space"));
    assert!(!mentions_tool("CALL|trim_spaces|hi", "trim_space"));
}

#[test]
fn task_call_rejects_a_sample_for_another_function() {
    let need = "NEED|double_list|fn(xs: &[i64]) -> Vec<i64>|xs.iter().map(|x| x * 2).collect()|double";
    assert_eq!(
        task_call(need, "answer: double_list(&[1, 2, 3]) = [2, 4, 6]"),
        Some("CALL|double_list|1, 2, 3".to_string())
    );
    assert_eq!(task_call(need, "answer: sort_asc(&[3, 1]) = [1, 3]"), None);
}

#[test]
fn expected_answer_uses_the_last_equal_sign() {
    assert_eq!(
        expected_answer("task\tprompt\tneed\tanswer:x=0..=3"),
        Some("3".to_string())
    );
}


#[test]
fn add_refuses_an_overflow() {
    assert_eq!(call("add", "9223372036854775807, 1"), None);
    assert_eq!(call("add", "2, 3"), Some("5".to_string()));
}

#[test]
fn unverifiable_evidence_is_reported_once() {
    let first = "{\"seq\":1,\"round\":1,\"kind\":\"ai_analysis\",\"model\":\"judge\",\"payload\":{\"subject\":\"one\",\"evidence\":[\"task_step.raw repeats 'is h'\"]}}";
    let second = "{\"seq\":2,\"round\":1,\"kind\":\"ai_analysis\",\"model\":\"judge\",\"payload\":{\"subject\":\"two\",\"evidence\":[\"task_step.raw repeats 'is h'\"]}}";
    let analysis = harness_lab::analyze::analyze(&[first.to_string(), second.to_string()]);
    let hits = analysis.findings.iter().filter(|f| f.contains("unverifiable evidence")).count();
    assert_eq!(hits, 1, "{:?}", analysis.findings);
}