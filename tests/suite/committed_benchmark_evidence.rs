//! The journal's adherence-claim must point at a committed measurement.

use std::path::Path;

#[test]
fn article_timing_cells_disclose_their_sample_counts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let article = std::fs::read_to_string(root.join("lab/article.md"))
        .expect("committed article");
    let row = article
        .lines()
        .find(|line| line.starts_with("| llama-adopt-r144 (cycle1) |"))
        .expect("committed arm row");
    // Long-task steps are now timed, so the arm covers every round.
    assert!(row.contains("359/359"), "{}", row);
}

#[test]
fn lab_headline_verdicts_are_recomputable_from_committed_raw_log() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let raw: Vec<String> = std::fs::read_to_string(root.join("lab/events.jsonl"))
        .expect("committed lab raw log")
        .lines()
        .map(str::to_string)
        .collect();
    let derived = harness_lab::bench::summarize(&raw).to_json();
    let recorded = std::fs::read_to_string(root.join("lab/benchmark.json"))
        .expect("committed headline benchmark artifact");
    assert_eq!(derived.trim(), recorded.trim(), "headline verdicts must be recomputable");
    let article = std::fs::read_to_string(root.join("lab/article.md"))
        .expect("committed article");
    assert!(article.contains("## Results"), "article must render the derived arms");
}

#[test]
fn heldout_qwen_verdict_is_recomputable_from_committed_raw_log() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let raw: Vec<String> = std::fs::read_to_string(
        root.join("lab/reports/heldout/qwen/events.jsonl"),
    )
    .expect("committed held-out qwen log")
    .lines()
    .map(str::to_string)
    .collect();
    let derived = harness_lab::bench::summarize(&raw).to_json();
    let recorded = std::fs::read_to_string(root.join("lab/reports/heldout/qwen/benchmark.json"))
        .expect("committed benchmark artifact");
    assert_eq!(derived.trim(), recorded.trim(), "held-out verdict must be recomputable");
}

#[test]
fn heldout_qwen_bracket_records_no_generalization_gain() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lines: Vec<String> = std::fs::read_to_string(
        root.join("lab/reports/heldout/qwen/events.jsonl"),
    )
    .expect("committed held-out qwen log")
    .lines()
    .map(str::to_string)
    .collect();
    let report = harness_lab::bench::summarize(&lines);
    let pair = &report.before_after()[0].2;
    assert_eq!(pair.verdict, harness_lab::bench::Verdict::Reject);
    assert!(pair.success_delta < -0.01);
    assert!(pair.same_tasks);
}

#[test]
fn qwen_model_declares_no_need_but_answers_correctly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lines: Vec<String> = std::fs::read_to_string(
        root.join("lab/reports/qwen-one/events.jsonl"),
    )
    .expect("committed qwen raw log")
    .lines()
    .map(str::to_string)
    .collect();
    let report = harness_lab::bench::summarize(&lines);
    let arm = report
        .arms
        .iter()
        .find(|arm| arm.model == "qwen")
        .expect("qwen arm");
    assert_eq!(arm.success_rate, 0.0);
    assert_eq!(arm.answer_rate, 1.0);
    assert_eq!(arm.rounds, 1);
}

#[test]
fn long_task_cap_rate_44_is_recomputable_from_committed_raw_log() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lines: Vec<String> = std::fs::read_to_string(
        root.join("lab/reports/long-task-cap/events.jsonl"),
    )
    .expect("committed cap-rate raw log")
    .lines()
    .map(str::to_string)
    .collect();
    let analysis = harness_lab::analyze::analyze(&lines);
    assert!((analysis.cap_rate - 0.44).abs() < 0.005, "{}", analysis.cap_rate);
    assert!(analysis
        .findings
        .iter()
        .any(|finding| finding.contains("cap hit in 44%")));
}

#[test]
fn qualified_citation_audit_emits_zero_unverifiable_findings_from_committed_log() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lines: Vec<String> = std::fs::read_to_string(
        root.join("lab/reports/evidence-citations/events.jsonl"),
    )
    .expect("committed citation fixture")
    .lines()
    .map(str::to_string)
    .collect();
    assert!(harness_lab::harness::evidence_supported(&lines, "task_step.raw"));
    let analysis = harness_lab::analyze::analyze(&lines);
    assert!(
        analysis
            .findings
            .iter()
            .all(|finding| !finding.contains("unverifiable evidence")),
        "{:?}",
        analysis.findings
    );
}

#[test]
fn llama_realmodel_before_timings_are_recomputable_from_committed_raw_log() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lines: Vec<String> = std::fs::read_to_string(
        root.join("lab/reports/realmodel-before/events.jsonl"),
    )
    .expect("committed realmodel-before raw log")
    .lines()
    .map(str::to_string)
    .collect();
    let report = harness_lab::bench::summarize(&lines);
    let arm = report
        .arms
        .iter()
        .find(|arm| arm.tag == "realmodel-before" && arm.model == "llama")
        .expect("realmodel-before arm");
    assert_eq!(arm.rounds, 5);
    assert_eq!(arm.mean_ms, 6972);
    assert_eq!(arm.median_ms, 3188);
    assert_eq!(arm.min_ms, 1229);
    assert_eq!(arm.max_ms, 17302);
}

#[test]
fn clean_bracket_adopt_is_recomputable_from_committed_raw_log() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lines: Vec<String> = std::fs::read_to_string(
        root.join("lab/reports/clean-bracket/events.jsonl"),
    )
    .expect("committed raw clean-bracket log")
    .lines()
    .map(str::to_string)
    .collect();
    let derived = harness_lab::bench::summarize(&lines).to_json();
    let recorded = std::fs::read_to_string(root.join("lab/clean-bracket/benchmark.json"))
        .expect("committed benchmark artifact");
    assert_eq!(derived.trim(), recorded.trim(), "Adopt verdict must be derivable from committed evidence");
}

#[test]
fn repair_gate_after_committed_artifact_records_long_task_model_done() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("lab/reports/repair-gate-after/events.jsonl");
    let text = std::fs::read_to_string(&path).expect("committed long-task artifact");
    assert!(text.contains("\"kind\":\"task_completed\""));
    assert!(text.contains("\"completion_source\":\"model_done\""));
    assert!(text.contains("\"steps\":3"));
    assert!(
        !text.contains("\"kind\":\"false_completion\""),
        "a DONE signal must not burn a repair turn"
    );
}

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
fn tokenbudget2_adopt_is_recomputable_from_committed_raw_log() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let raw: Vec<String> = std::fs::read_to_string(
        root.join("lab/reports/tokenbudget2/events.jsonl"),
    )
    .expect("committed raw tokenbudget2 log")
    .lines()
    .map(str::to_string)
    .collect();
    let derived = harness_lab::bench::summarize(&raw).to_json();
    let recorded = std::fs::read_to_string(root.join("lab/tokenbudget2/benchmark.json"))
        .expect("committed benchmark artifact");
    assert_eq!(derived.trim(), recorded.trim(), "Adopt must be derivable from committed evidence");
}

#[test]
fn recheck_bracket_reject_is_recomputable_from_committed_raw_log() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let raw: Vec<String> = std::fs::read_to_string(
        root.join("lab/reports/recheck-bracket/events.jsonl"),
    )
    .expect("committed raw recheck-bracket log")
    .lines()
    .map(str::to_string)
    .collect();
    let derived = harness_lab::bench::summarize(&raw).to_json();
    let recorded = std::fs::read_to_string(root.join("lab/recheck-bracket/benchmark.json"))
        .expect("committed benchmark artifact");
    assert_eq!(derived.trim(), recorded.trim(), "Reject must be derivable from committed evidence");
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
