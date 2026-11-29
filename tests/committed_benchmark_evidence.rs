//! The journal's adherence-claim must point at a committed measurement.

use std::path::Path;

#[test]
fn clean_bracket_adopt_reason_is_success_improved() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("lab/clean-bracket/benchmark.json");
    let text = std::fs::read_to_string(&path).expect("committed benchmark artifact");
    assert!(
        text.contains("\"reason\":\"success improved\""),
        "Adopt must credit the success-rate gain"
    );
}

#[test]
fn clean_bracket_committed_benchmark_records_real_model_success_gain() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("lab/clean-bracket/benchmark.json");
    let text = std::fs::read_to_string(&path).expect("committed benchmark artifact");
    for expected in [
        "\"success_delta\":1",
        "\"adherence_delta\":1",
        "\"verdict\":\"Adopt\"",
        "\"same_tasks\":true",
    ] {
        assert!(text.contains(expected), "missing {} in benchmark.json", expected);
    }
}

#[test]
fn tokenbudget2_committed_benchmark_records_success_gain_verdict() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("lab/tokenbudget2/benchmark.json");
    let text = std::fs::read_to_string(&path).expect("committed benchmark artifact");
    for expected in [
        "\"success_delta\":0.5",
        "\"verdict\":\"Adopt\"",
        "\"reason\":\"success improved\"",
        "\"same_tasks\":true",
    ] {
        assert!(text.contains(expected), "missing {} in benchmark.json", expected);
    }
}

#[test]
fn recheck_bracket_committed_benchmark_records_adherence_delta() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("lab/recheck-bracket/benchmark.json");
    let text = std::fs::read_to_string(&path).expect("committed benchmark artifact");
    assert!(
        text.contains("\"adherence_delta\":-0.5"),
        "missing measured adherence_delta in benchmark.json"
    );
    assert!(text.contains("\"same_tasks\":true"));
}
