//! Turn the raw audit log into before/after evidence and cross-model findings.

use std::collections::{BTreeMap, BTreeSet};

use crate::events::{extract_list, extract_num, extract_str};
use crate::needs::parse_needs;

/// Interpreted evidence for one round.
#[derive(Clone, Debug, Default)]
pub struct RoundAnalysis {
    pub round: u64,
    pub model: String,
    pub task_id: String,
    pub prompt: String,
    pub prompt_text: String,
    pub tag: String,
    /// Repeat-trial identifier; empty on a plain single run.
    pub trial: String,
    pub conversation: String,
    pub harness_rev: String,
    pub step: usize,
    pub steps_total: usize,
    pub before: Vec<String>,
    pub after: Vec<String>,
    pub before_count: u128,
    pub before_count_recorded: bool,
    pub after_count: u128,
    pub after_count_recorded: bool,
    pub needs: Vec<String>,
    pub had_need_lines: bool,
    pub declared_none: bool,
    /// A protocol-aware round (probe/answer) that was expected to speak NEED.
    /// Long-task turns are one prompt with no declaration phase (G-018), so
    /// their silence is not a protocol violation.
    pub protocol_expected: bool,
    pub malformed: Vec<String>,
    pub duplicates: Vec<String>,
    pub added: Vec<String>,
    pub added_recorded: bool,
    pub probe_ms: u128,
    pub probe_ms_recorded: bool,
    pub evolve_ms: u128,
    pub evolve_ms_recorded: bool,
    pub answer_ms: u128,
    pub answer_ms_recorded: bool,
    pub total_ms: u128,
    pub total_ms_recorded: bool,
    pub prompt_tokens: u128,
    pub tokens_recorded: bool,
    pub completion_tokens: u128,
    pub model_call_ms: u128,
    pub model_call_ms_recorded: bool,
    pub success: Option<bool>,
    pub tool_calls: Vec<String>,
    pub tool_call_success: Option<bool>,
    pub echo_detected: Option<bool>,
    pub final_answer: String,
    pub answer_recorded: bool,
    pub context_pct: u128,
    pub context_pct_recorded: bool,
    pub raw_probe: String,
    pub probe_recorded: bool,
    pub final_response: String,
}

/// Aggregated view of one model across all its rounds.
#[derive(Clone, Debug, Default)]
pub struct ModelAnalysis {
    pub model: String,
    pub rounds: usize,
    pub tasks: Vec<String>,
    pub requested: BTreeSet<String>,
    pub added: BTreeSet<String>,
    pub total_ms: u128,
    pub timed_rounds: usize,
}

/// One AI review of a blind agent's response.
#[derive(Clone, Debug)]
pub struct AiEntry {
    pub round: u64,
    pub subject: String,
    pub judge: String,
    pub conversation: String,
    pub review: AiAnalysis,
}

/// One recorded autopilot cycle, rendered into articles for audit.
#[derive(Clone, Debug, Default)]
pub struct AutopilotCycle {
    pub round: u64,
    pub verdict: String,
    pub reason: String,
    pub reason_recorded: bool,
    pub score: u8,
    pub score_recorded: bool,
    pub prompt_tokens: u128,
    pub prompt_tokens_recorded: bool,
    pub completion_tokens: u128,
    pub completion_tokens_recorded: bool,
    pub call_ms: u128,
    pub call_ms_recorded: bool,
    pub judge: String,
    pub keep_last: u128,
    pub keep_last_recorded: bool,
    pub added: Vec<String>,
    pub added_recorded: bool,
    pub test_file: String,
}

/// Verification of a generated benchmark test.
#[derive(Clone, Debug, Default)]
pub struct SelfTest {
    pub round: u64,
    pub test_file: String,
    pub passed: Option<bool>,
    pub capability_verified: Option<bool>,
    pub test_ms: Option<u128>,
}

/// Whole-lab analysis.
#[derive(Debug, Default)]
pub struct Analysis {
    pub rounds: Vec<RoundAnalysis>,
    pub models: Vec<ModelAnalysis>,
    pub all_functions: BTreeSet<String>,
    /// Functions requested by more than one distinct model.
    pub shared: BTreeSet<String>,
    /// Model name -> functions only that model requested.
    pub unique: BTreeMap<String, BTreeSet<String>>,
    /// Human-readable findings produced from the evidence.
    pub findings: Vec<String>,
    /// AI reviews of blind responses, in log order.
    pub ai: Vec<AiEntry>,
    /// Autonomous sessions, in log order.
    pub autopilot_cycles: Vec<AutopilotCycle>,
    /// Generated-test verification results.
    pub self_tests: Vec<SelfTest>,
    pub incomplete_tasks: usize,
    pub judge_agreements: usize,
    pub judge_disagreements: usize,
    pub judge_unparsed: usize,
    pub judge_false_accepts: usize,
    pub judge_false_rejects: usize,
    pub ground_truth_judged: usize,
    pub judge_truth_matches: usize,
    /// task id -> (ground-truth verdicts, second-judge matches).
    pub ground_truth_by_task: BTreeMap<String, (usize, usize)>,
    /// Completed without the verifier supplying the answer.
    pub model_completions: usize,
    /// Completed because the verifier supplied the expected value.
    pub assisted_completions: usize,
    /// Unassisted worker answers that matched / missed ground truth.
    pub worker_correct: usize,
    pub worker_wrong: usize,
    /// Tool-call events, unusable arguments, and verified tool completions.
    pub tool_calls: usize,
    pub tool_call_failures: usize,
    pub tool_completions: usize,
    /// Executed calls whose argument the harness filled from the task.
    pub tool_filled: usize,
    /// task id -> (model completions, verifier-assisted completions).
    pub completion_by_task: BTreeMap<String, (usize, usize)>,
    /// task id -> (unassisted correct answers, unassisted wrong answers).
    pub worker_by_task: BTreeMap<String, (usize, usize)>,
    pub cap_rate: f64,
}

fn zip_pairs(left: Vec<String>, right: Vec<String>) -> Vec<(String, String)> {
    left.into_iter().zip(right).collect()
}

fn zip_triples(
    first: Vec<String>,
    second: Vec<String>,
    third: Vec<String>,
) -> Vec<(String, String, String)> {
    first
        .into_iter()
        .zip(second)
        .zip(third)
        .map(|((a, b), c)| (a, b, c))
        .collect()
}

/// Build an [`Analysis`] from raw JSONL lines of the event log.
pub fn analyze(lines: &[String]) -> Analysis {
    let mut by_round: BTreeMap<u64, RoundAnalysis> = BTreeMap::new();
    let mut ai_entries: Vec<AiEntry> = Vec::new();
    let mut autopilot_cycles: Vec<AutopilotCycle> = Vec::new();
    let mut last_judge = String::new();
    let mut self_tests: Vec<SelfTest> = Vec::new();
    let mut incomplete_tasks = 0usize;
    let mut verification_failures = 0usize;
    let mut judge_agreements = 0usize;
    let mut judge_disagreements = 0usize;
    let mut judge_unparsed = 0usize;
    let mut judge_false_accepts = 0usize;
    let mut judge_false_rejects = 0usize;
    let mut ground_truth_judged = 0usize;
    let mut judge_truth_matches = 0usize;
    let mut ground_truth_by_task: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut model_completions = 0usize;
    let mut assisted_completions = 0usize;
    let mut worker_correct = 0usize;
    let mut worker_wrong = 0usize;
    let mut tool_calls = 0usize;
    let mut tool_call_failures = 0usize;
    let mut tool_completions = 0usize;
    let mut tool_filled = 0usize;
    let mut completion_by_task: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut worker_by_task: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    // Older judgement events have no task_id; their conversation still maps
    // to the task through the task_step that produced it.
    let mut conversation_task: BTreeMap<String, String> = BTreeMap::new();
    for line in lines {
        if let (Some(conversation), Some(task)) =
            (extract_str(line, "conversation"), extract_str(line, "task_id"))
        {
            if !conversation.is_empty() && !task.is_empty() {
                conversation_task.insert(conversation, task);
            }
        }
    }
    let task_for = |line: &str| {
        extract_str(line, "task_id")
            .filter(|task| !task.is_empty())
            .or_else(|| {
                extract_str(line, "conversation")
                    .and_then(|conversation| conversation_task.get(&conversation).cloned())
            })
    };

    for line in lines {
        let Some(round) = extract_num(line, "round") else {
            continue;
        };
        let kind = extract_str(line, "kind").unwrap_or_default();
        if kind == "tool_call" {
            tool_calls += 1;
            if extract_str(line, "ok").as_deref() == Some("false") {
                tool_call_failures += 1;
            }
            if extract_str(line, "arg_source").as_deref() == Some("task")
                && extract_str(line, "ok").as_deref() != Some("false")
            {
                tool_filled += 1;
            }
            continue;
        }
        if kind == "task_completed" {
            if extract_str(line, "completion_source").as_deref() == Some("model_tool_call") {
                tool_completions += 1;
                continue;
            }
            let assisted = extract_str(line, "completion_source").as_deref()
                == Some("verifier_fallback");
            if assisted {
                assisted_completions += 1;
            } else {
                model_completions += 1;
            }
            if let Some(task) = extract_str(line, "task_id").filter(|task| !task.is_empty()) {
                let entry = completion_by_task.entry(task).or_default();
                if assisted {
                    entry.1 += 1;
                } else {
                    entry.0 += 1;
                }
            }
            continue;
        }
        if kind == "verification_failed" {
            verification_failures += 1;
            continue;
        }
        if line.contains("\"matches_ground_truth\":\"true\"") {
            judge_truth_matches += 1;
        }
        if let Some(task) = task_for(line) {
            if let Some(matches) = extract_str(line, "matches_ground_truth") {
                let entry = ground_truth_by_task.entry(task).or_default();
                if matches == "true" {
                    entry.1 += 1;
                }
            }
        }
        if kind == "ground_truth_judgement" {
            if let Some(task) = task_for(line) {
                ground_truth_by_task.entry(task).or_default().0 += 1;
            }
            ground_truth_judged += 1;
            // Only a recorded, unassisted completion counts for worker
            // capability; older events have no provenance and are unknown.
            match extract_str(line, "completion_source").as_deref() {
                // Harness-supplied and harness-executed answers are not
                // unassisted worker capability.
                Some("verifier_fallback") | Some("model_tool_call") | None => {}
                Some(_) => {
                    let correct = match extract_str(line, "verdict").as_deref() {
                        Some("accept") => {
                            worker_correct += 1;
                            Some(true)
                        }
                        Some("reject") => {
                            worker_wrong += 1;
                            Some(false)
                        }
                        _ => None,
                    };
                    if let (Some(correct), Some(task)) = (correct, task_for(line)) {
                        let entry = worker_by_task.entry(task).or_default();
                        if correct {
                            entry.0 += 1;
                        } else {
                            entry.1 += 1;
                        }
                    }
                }
            }
            continue;
        }
        if kind == "judge_agreement" {
            judge_agreements += 1;
            continue;
        }
        if kind == "judge_disagreement" {
            judge_disagreements += 1;
            continue;
        }
        if kind == "judge_unparsed" {
            judge_unparsed += 1;
            continue;
        }
        if kind == "judge_false_reject" {
            judge_false_rejects += 1;
            continue;
        }
        if kind == "judge_false_accept" {
            judge_false_accepts += 1;
            continue;
        }
        if matches!(
            kind.as_str(),
            "blind_start"
                | "blind_response"
                | "blind_end"
                | "task_question"
                | "task_answer_repair"
                | "task_answer"
                | "task_completed"
                | "placeholder_completion"
                | "false_completion"
                | "capability_removed"
                | "remasure_scheduled"
                | "review_draft"
                | "defect_fix_applied"
                | "risk_mitigation_applied"
                | "early_stop"
                | "autopilot_rejected"
                | "autopilot_tune"
                | "autopilot_stopped"
                | "autopilot_satisfied"
                | "autopilot_score_regression"
                | "autopilot_low_confidence"
                | "incomplete_summary"
                | "function_rejected"
                | "stall_recovery"
                | "verifier_fallback"
                | "placeholder_recovered"
                | "protocol_retry"
                | "protocol_retry_failed"
                | "answer_repair"
                | "answer_repair_failed"
                | "context_pressure"
                | "capability_already_present"
                | "capability_withheld"
                | "inventory_compile_check"
                | "autopilot_stagnant"
                | "review_missing"
        ) {
            continue;
        }
        if kind == "ai_analysis" {
            let judge_key = format!(
                "{}/{}",
                extract_str(line, "model").unwrap_or_default(),
                extract_str(line, "subject").unwrap_or_default()
            );
            if !judge_key.is_empty() && !judge_key.starts_with('/') {
                last_judge = judge_key;
            }
            let reason = extract_str(line, "reason").unwrap_or_default();
            ai_entries.push(AiEntry {
                round: round as u64,
                subject: extract_str(line, "subject").unwrap_or_default(),
                judge: extract_str(line, "model").unwrap_or_default(),
                conversation: extract_str(line, "conversation").unwrap_or_default(),
                review: AiAnalysis {
                    verdict: extract_str(line, "verdict").filter(|value| !value.is_empty()),
                    verdict_reason: extract_str(line, "verdict_reason")
                    .filter(|value| !value.is_empty())
                    .or_else(|| extract_str(line, "reason"))
                    .unwrap_or_default(),
                    score: extract_num(line, "score").and_then(|n| u8::try_from(n).ok()).filter(|_| !reason.is_empty()),
                    score_reason: reason,
                    confidence: extract_num(line, "confidence")
                .and_then(|n| u8::try_from(n).ok())
                .filter(|value| *value > 0),
                    needs: zip_pairs(extract_list(line, "need_capability"), extract_list(line, "need_why")),
                    drops: zip_pairs(extract_list(line, "drop_element"), extract_list(line, "drop_why")),
                    edits: zip_triples(
                        extract_list(line, "edit_element"),
                        extract_list(line, "edit_new_behaviour"),
                        extract_list(line, "edit_why"),
                    ),
                    defects: zip_triples(
                        extract_list(line, "defect_observed"),
                        extract_list(line, "defect_expected"),
                        extract_list(line, "defect_severity"),
                    ),
                    strengths: zip_pairs(extract_list(line, "strength"), extract_list(line, "strength_evidence")),
                    risks: zip_pairs(extract_list(line, "risk"), extract_list(line, "risk_mitigation")),
                    evidence: extract_list(line, "evidence"),
                },
            });
            continue;
        }
        if kind == "task_incomplete" {
            incomplete_tasks += 1;
            continue;
        }
        if kind == "autopilot_test" {
            self_tests.push(SelfTest {
                round: round as u64,
                test_file: extract_str(line, "test_file").unwrap_or_default(),
                capability_verified: extract_str(line, "capability_verified")
                    .and_then(|value| match value.as_str() {
                        "true" => Some(true),
                        "false" => Some(false),
                        _ => None,
                    }),
                passed: extract_str(line, "passed").and_then(|value| match value.as_str() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                }),
                test_ms: extract_num(line, "test_ms"),
            });
            continue;
        }
        if kind == "autopilot_cycle" {
            autopilot_cycles.push(AutopilotCycle {
                judge: last_judge.clone(),
                round: round as u64,
                verdict: extract_str(line, "verdict").unwrap_or_default(),
                reason: extract_str(line, "reason").unwrap_or_default(),
                reason_recorded: extract_str(line, "reason").is_some(),
                score: extract_num(line, "score").unwrap_or(0) as u8,
                score_recorded: extract_num(line, "score").is_some(),
                prompt_tokens: extract_num(line, "prompt_tokens").unwrap_or(0),
                prompt_tokens_recorded: extract_num(line, "prompt_tokens").is_some(),
                completion_tokens: extract_num(line, "completion_tokens").unwrap_or(0),
                completion_tokens_recorded: extract_num(line, "completion_tokens").is_some(),
                call_ms: extract_num(line, "call_ms").unwrap_or(0),
                call_ms_recorded: extract_num(line, "call_ms").is_some(),
                keep_last: extract_num(line, "keep_last").unwrap_or(0),
                keep_last_recorded: extract_num(line, "keep_last").is_some(),
                added: extract_list(line, "added"),
                added_recorded: line.contains("\"added\""),
                test_file: extract_str(line, "test_file").unwrap_or_default(),
            });
            continue;
        }
        let entry = by_round.entry(round as u64).or_default();
        entry.round = round as u64;
        match kind.as_str() {
            "task_step" => {
                // Long-task sessions have no round_start; their tag and
                // conversation are the only keys that reach benchmark arms.
                entry.model = extract_str(line, "model").unwrap_or_default();
                entry.tag = extract_str(line, "tag").unwrap_or_default();
                entry.trial = extract_str(line, "trial").unwrap_or_default();
                entry.conversation = extract_str(line, "conversation").unwrap_or_default();
                entry.task_id = extract_str(line, "task_id").unwrap_or_default();
                // Each step logs its own duration and tokens; the round total
                // is their sum, so long-task arms keep real timing samples.
                entry.total_ms += extract_num(line, "step_ms").unwrap_or(0);
                entry.total_ms_recorded |= extract_num(line, "step_ms").is_some();
                entry.model_call_ms += extract_num(line, "model_call_ms").unwrap_or(0);
                entry.model_call_ms_recorded |= extract_num(line, "model_call_ms").is_some();
                entry.prompt_tokens += extract_num(line, "prompt_tokens").unwrap_or(0);
                entry.completion_tokens += extract_num(line, "completion_tokens").unwrap_or(0);
                entry.tokens_recorded |= extract_num(line, "prompt_tokens").is_some()
                    || extract_num(line, "completion_tokens").is_some();
                entry.context_pct = entry
                    .context_pct
                    .max(extract_num(line, "context_pct").unwrap_or(0));
                entry.context_pct_recorded |= extract_num(line, "context_pct").is_some();
            }
            "round_start" => {
                entry.protocol_expected = true;
                entry.model = extract_str(line, "model").unwrap_or_default();
                entry.task_id = extract_str(line, "task_id").unwrap_or_default();
                entry.prompt = extract_str(line, "prompt").unwrap_or_default();
                entry.prompt_text = extract_str(line, "prompt_text").unwrap_or_default();
                entry.tag = extract_str(line, "tag").unwrap_or_default();
                entry.conversation = extract_str(line, "conversation").unwrap_or_default();
                entry.harness_rev = extract_str(line, "harness_rev").unwrap_or_default();
                entry.step = extract_num(line, "step").unwrap_or(0) as usize;
                entry.steps_total = extract_num(line, "steps_total").unwrap_or(0) as usize;
                entry.before = extract_list(line, "available_before");
            }
            "needs_declared" => {
                entry.protocol_expected = true;
                entry.needs =
                    crate::harness::verifiable_capabilities(&extract_list(line, "names"));
                entry.had_need_lines = extract_str(line, "had_need_lines").as_deref() == Some("true");
                entry.declared_none = extract_str(line, "declared_none").as_deref() == Some("true");
                entry.malformed = extract_list(line, "malformed");
                entry.duplicates = extract_list(line, "duplicates");
                entry.raw_probe = extract_str(line, "raw_probe").unwrap_or_default();
            entry.probe_recorded = line.contains("\"raw_probe\"");
                entry.probe_ms = extract_num(line, "probe_ms").unwrap_or(0);
            entry.probe_ms_recorded |= extract_num(line, "probe_ms").is_some();
                entry.model_call_ms += extract_num(line, "model_call_ms").unwrap_or(0);
            entry.model_call_ms_recorded |= extract_num(line, "model_call_ms").is_some();
                entry.context_pct = entry
                    .context_pct
                    .max(extract_num(line, "context_pct").unwrap_or(0));
            entry.context_pct_recorded |= extract_num(line, "context_pct").is_some();
                entry.tool_calls.extend(extract_list(line, "tool_calls"));
                if let Some(ok) = extract_str(line, "tool_call_success").and_then(|value| match value.as_str() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                }) {
                    // Any logged failure fails the round, regardless of order.
                    entry.tool_call_success = Some(entry.tool_call_success.unwrap_or(true) && ok);
                }
            }
            "functions_added" => {
                entry.added_recorded = true;
                entry.added = extract_list(line, "added");
                entry.after = extract_list(line, "available_after");
                entry.evolve_ms = extract_num(line, "evolve_ms").unwrap_or(0);
            entry.evolve_ms_recorded |= extract_num(line, "evolve_ms").is_some();
            }
            "agent_response" => {
                entry.final_response = extract_str(line, "raw").unwrap_or_default();
                entry.answer_ms = extract_num(line, "answer_ms").unwrap_or(0);
            entry.answer_ms_recorded |= extract_num(line, "answer_ms").is_some();
                entry.model_call_ms += extract_num(line, "model_call_ms").unwrap_or(0);
            entry.model_call_ms_recorded |= extract_num(line, "model_call_ms").is_some();
                entry.context_pct = entry
                    .context_pct
                    .max(extract_num(line, "context_pct").unwrap_or(0));
            entry.context_pct_recorded |= extract_num(line, "context_pct").is_some();
                entry.tool_calls.extend(extract_list(line, "tool_calls"));
                if let Some(ok) = extract_str(line, "tool_call_success").and_then(|value| match value.as_str() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                }) {
                    // Any logged failure fails the round, regardless of order.
                    entry.tool_call_success = Some(entry.tool_call_success.unwrap_or(true) && ok);
                }
            }
            "round_end" => {
                entry.total_ms = extract_num(line, "total_ms").unwrap_or(0);
                entry.total_ms_recorded = extract_num(line, "total_ms").is_some();
                entry.prompt_tokens = extract_num(line, "prompt_tokens_total")
                    .or_else(|| extract_num(line, "prompt_tokens"))
                    .unwrap_or(0);
                entry.tokens_recorded = extract_num(line, "prompt_tokens_total")
                    .or_else(|| extract_num(line, "prompt_tokens"))
                    .or_else(|| extract_num(line, "completion_tokens_total"))
                    .or_else(|| extract_num(line, "completion_tokens"))
                    .is_some();
                entry.completion_tokens = extract_num(line, "completion_tokens_total")
                    .or_else(|| extract_num(line, "completion_tokens"))
                    .unwrap_or(0);
                entry.model_call_ms += extract_num(line, "model_call_ms").unwrap_or(0);
            entry.model_call_ms_recorded |= extract_num(line, "model_call_ms").is_some();
                entry.context_pct = entry
                    .context_pct
                    .max(extract_num(line, "context_pct").unwrap_or(0));
            entry.context_pct_recorded |= extract_num(line, "context_pct").is_some();
                entry.before_count_recorded = extract_num(line, "functions_before").is_some();
                entry.before_count = extract_num(line, "functions_before").unwrap_or(0);
                entry.after_count_recorded = extract_num(line, "functions_after").is_some();
        entry.after_count = extract_num(line, "functions_after").unwrap_or(0);
            entry.success = extract_str(line, "success").and_then(|value| match value.as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            });
            entry.echo_detected = match extract_str(line, "echo_detected").as_deref() {
                Some("true") => Some(true),
                Some("false") => Some(false),
                _ => entry.echo_detected,
            };
                entry.answer_recorded = extract_str(line, "final_answer").is_some();
                entry.final_answer = extract_str(line, "final_answer").unwrap_or_default();
            }
            _ => {}
        }
    }

    let rounds: Vec<RoundAnalysis> = by_round.into_values().collect();
    let mut model_map: BTreeMap<String, ModelAnalysis> = BTreeMap::new();
    for r in &rounds {
        let m = model_map.entry(r.model.clone()).or_default();
        m.model = r.model.clone();
        m.rounds += 1;
        m.tasks.push(r.task_id.clone());
        m.requested.extend(r.needs.iter().cloned());
        m.added.extend(r.added.iter().cloned());
        m.total_ms += r.total_ms;
        if r.total_ms_recorded {
            m.timed_rounds += 1;
        }
    }

    let mut request_count: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for m in model_map.values() {
        let requested: Vec<String> = m.requested.iter().cloned().collect();
        for name in crate::harness::verifiable_capabilities(&requested) {
            request_count.entry(name).or_default().insert(m.model.clone());
        }
    }
    let shared: BTreeSet<String> = request_count
        .iter()
        .filter(|(_, models)| models.len() > 1)
        .map(|(name, _)| name.clone())
        .collect();
    let all_functions: BTreeSet<String> = request_count.keys().cloned().collect();
    let unique: BTreeMap<String, BTreeSet<String>> = model_map
        .values()
        .map(|m| {
            let only: BTreeSet<String> = m
                .requested
                .iter()
                .filter(|name| !shared.contains(*name))
                .cloned()
                .collect();
            (m.model.clone(), only)
        })
        .collect();

    // Findings are derived, never stored in the log.
    let mut findings = Vec::new();
    for r in &rounds {
        if r.needs.is_empty() {
            if r.declared_none {
                findings.push(format!(
                    "round {} ({} / {}): agent explicitly declared no functions needed",
                    r.round, r.model, r.task_id
                ));
            } else if r.protocol_expected && !r.had_need_lines {
                findings.push(format!(
                    "round {} ({} / {}): agent ignored the NEED protocol -- no declaration lines in its raw response",
                    r.round, r.model, r.task_id
                ));
            } else {
                findings.push(format!(
                    "round {} ({} / {}): {} malformed NEED line(s): {}",
                    r.round,
                    r.model,
                    r.task_id,
                    r.malformed.len(),
                    r.malformed.join(" | ")
                ));
            }
        } else if r.added.is_empty() {
            if r.added_recorded {
                findings.push(format!(
                    "round {} ({} / {}): {} requested but 0 added (already present or duplicate)",
                    r.round,
                    r.model,
                    r.task_id,
                    r.needs.len()
                ));
            } else {
                findings.push(format!(
                    "round {} ({} / {}): {} requested but function additions not logged",
                    r.round,
                    r.model,
                    r.task_id,
                    r.needs.len()
                ));
            }
        }
    }
    if let Some(slowest) = rounds
        .iter()
        .filter(|round| round.total_ms > 0)
        .max_by_key(|round| round.total_ms)
    {
        findings.push(format!(
            "slowest round: {} at {}ms ({} / {})",
            slowest.round, slowest.total_ms, slowest.model, slowest.task_id
        ));
    }
    for r in &rounds {
        if !r.duplicates.is_empty() {
            findings.push(format!(
                "round {} ({} / {}): duplicate needs ignored: {}",
                r.round,
                r.model,
                r.task_id,
                r.duplicates.join(", ")
            ));
        }
        if !r.tool_calls.is_empty() && r.tool_call_success == Some(false) {
            findings.push(format!(
                "round {} ({} / {}): a requested tool call was not available",
                r.round, r.model, r.task_id
            ));
        }
    }
    if incomplete_tasks > 0 {
        findings.push(format!(
            "{} long task(s) ended without DONE -- check the turn budget or the task prompt",
            incomplete_tasks
        ));
    }
    if verification_failures > 0 {
        findings.push(format!(
            "{} answer(s) failed verification against the task's expected result",
            verification_failures
        ));
    }
    if judge_disagreements > 0 {
        findings.push(format!(
            "{} judge disagreement(s): the second judge profile reached a different verdict",
            judge_disagreements
        ));
    }
    if judge_false_accepts > 0 {
        findings.push(format!(
            "{} second-judge false accept(s): accepted an answer the verifier refused",
            judge_false_accepts
        ));
    }
    let mut unverifiable: BTreeSet<&str> = BTreeSet::new();
    for entry in &ai_entries {
        for citation in &entry.review.evidence {
            if !crate::harness::evidence_supported(&lines, citation) {
                unverifiable.insert(citation.as_str());
            }
        }
    }
    for citation in unverifiable {
        findings.push(format!(
            "AI review cites unverifiable evidence '{}' -- not present in the log",
            citation
        ));
    }
    if autopilot_cycles.len() >= 3 {
        let tail = &autopilot_cycles[autopilot_cycles.len() - 3..];
        let same_verdict = tail.iter().all(|cycle| cycle.verdict == tail[0].verdict);
        // Re-declaring the same capability is not a gain. Compare the sets of
        // added names, not just whether the lists are empty: a judge that keeps
        // asking for `formatter` is as stuck as one that asks for nothing.
        let baseline: BTreeSet<&str> = tail[0]
            .added
            .iter()
            .map(String::as_str)
            .collect();
        let no_new_capability = tail.iter().all(|cycle| {
            cycle
                .added
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>()
                == baseline
        });
        let evidence_recorded = tail
            .iter()
            .all(|cycle| !cycle.verdict.is_empty() && cycle.added_recorded);
        if evidence_recorded && same_verdict && no_new_capability {
            findings.push(format!(
                "autopilot stagnant: last {} cycles all '{}' with no new capability -- change strategy or stop",
                tail.len(),
                tail[0].verdict
            ));
        }
    }
    let review_repeats = repeated_review_count(&lines);
    if review_repeats >= 3 {
        findings.push(format!(
            "judge repeated the same verdict/capability pair {} times -- reviews are template-driven, not independent evidence",
            review_repeats
        ));
    }
    if shared.is_empty() && model_map.len() > 1 {
        findings.push("no function was requested by more than one model".to_string());
    }

    // Autopilot cycles are judge reviews, not long-task sessions with a turn
    // budget; including them understates the cap-hit rate.
    let finished_tasks = crate::harness::count_task_completed(&lines);
    let total_tasks = finished_tasks + incomplete_tasks;
    if total_tasks > 0 && incomplete_tasks > 0 {
        findings.push(format!(
            "long-task cap hit in {:.0}% ({} of {} sessions) -- raise max_steps or shorten the task",
            incomplete_tasks as f64 / total_tasks as f64 * 100.0,
            incomplete_tasks,
            total_tasks
        ));
    }
    let steps = lines
        .iter()
        .filter(|line| line.contains("\"kind\":\"task_step\""))
        .count();
    let failed_generated = self_tests
        .iter()
        .filter(|test| test.passed == Some(false))
        .count();
    let recorded_generated = self_tests
        .iter()
        .filter(|test| test.passed.is_some())
        .count();
    let unverified_generated = self_tests
        .iter()
        .filter(|test| test.capability_verified == Some(false))
        .count();
    if recorded_generated > 0 {
        findings.push(format!(
            "generated tests: {} failed of {} recorded, {} did not verify their capability",
            failed_generated, recorded_generated, unverified_generated
        ));
    }
    let (completed, placeholders, repairs) = completion_metrics(&lines);
    let (model_done, stall, fallback, recovered) = completion_source_counts(&lines);
    if steps > 0 {
        findings.push(format!(
            "long-task turns {}: completed {}, placeholder DONE {} ({:.0}%), answer repair {} ({:.0}%) -- tighten the DONE prompt or repair rule",
            steps,
            completed,
            placeholders,
            placeholders as f64 * 100.0 / steps as f64,
            repairs,
            repairs as f64 * 100.0 / steps as f64
        ));
        findings.push(format!(
            "completion sources: model_done {}, stall_recovery {}, verifier_fallback {}, placeholder_recovered {}",
            model_done, stall, fallback, recovered
        ));
    }
    let cap_rate = if total_tasks == 0 {
        0.0
    } else {
        incomplete_tasks as f64 / total_tasks as f64
    };

    Analysis {
        rounds,
        models: model_map.into_values().collect(),
        all_functions,
        shared,
        unique,
        findings,
        ai: ai_entries,
        autopilot_cycles,
        self_tests,
        incomplete_tasks,
        judge_agreements,
        judge_disagreements,
        judge_unparsed,
        judge_false_accepts,
        judge_false_rejects,
        ground_truth_judged,
        judge_truth_matches,
        ground_truth_by_task,
        model_completions,
        assisted_completions,
        worker_correct,
        worker_wrong,
        tool_calls,
        tool_call_failures,
        tool_completions,
        tool_filled,
        completion_by_task,
        worker_by_task,
        cap_rate,
    }
}

/// How many judge reviews repeat a verdict/capability pair already seen.
/// A high count means the loop is re-reading a template, not independent
/// evidence, and must be reported rather than silently trusted.
pub fn repeated_review_count(lines: &[String]) -> usize {
    let mut seen: BTreeSet<(String, String, String)> = BTreeSet::new();
    let mut repeats = 0;
    for line in lines {
        if !line.contains("\"kind\":\"ai_analysis\"") {
            continue;
        }
        let verdict = extract_str(line, "verdict").unwrap_or_default();
        if verdict.is_empty() {
            continue;
        }
        let key = (
            extract_str(line, "model").unwrap_or_default(),
            verdict,
            extract_list(line, "need_capability")
                .first()
                .cloned()
                .unwrap_or_default(),
        );
        if !seen.insert(key) {
            repeats += 1;
        }
    }
    repeats
}

/// Long-task outcomes that are written to the log but not carried by
/// `Analysis`: completed tasks, placeholder DONE lines and answer repairs.
    #[test]
    fn capability_declared_respects_removal_tombstones() {
        let lines = vec![
            "{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"bad_gate\",\"add\"]}}".to_string(),
            "{\"kind\":\"capability_removed\",\"payload\":{\"name\":\"bad_gate\"}}".to_string(),
        ];
        assert!(!capability_declared(&lines, "bad_gate"));
        assert!(capability_declared(&lines, "add"));
    }

    #[test]
    fn logged_capability_evidence_keeps_withdrawal_tombstones() {
        let lines = vec![
            "{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"kept\",\"withdrawn\"]}}".to_string(),
            "{\"kind\":\"capability_removed\",\"payload\":{\"name\":\"withdrawn\"}}".to_string(),
        ];
        let snapshot = logged_capability_evidence(
            &lines,
            &["kept".to_string(), "withdrawn".to_string()],
        );
        assert!(capability_declared(&snapshot, "kept"));
        assert!(!capability_declared(&snapshot, "withdrawn"));
    }

    #[test]
    fn generated_capability_evidence_must_come_from_the_logged_cycle() {
        let logged = vec![
            "{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"add\"],\"conversation\":\"c1\",\"tag\":\"cycle1\"}}".to_string(),
        ];
        let snapshot = logged_capability_evidence(
            &logged,
            &["add".to_string(), "ghost".to_string()],
        );
        assert_eq!(snapshot.len(), 1);
        assert!(snapshot[0].contains("\"conversation\""));
        assert!(!snapshot.iter().any(|line| line.contains("ghost")));
    }

    #[test]
    fn capability_declared_rejects_hash_stub_capabilities() {
        let lines = capability_evidence_lines(&["cap_dee2dc".to_string(), "sum_pair".to_string()]);
        assert!(!capability_declared(&lines, "cap_dee2dc"));
        assert!(capability_declared(&lines, "sum_pair"));
    }

    #[test]
    fn prompt_text_protocol_examples_do_not_count_as_a_review() {
        let draft = vec!["NEED|add|from log".to_string()];
        let event = r#"{"kind":"ai_analysis","payload":{"prompt_text":"Reply with VERDICT|revise|x SCORE|5|y","verdict":"","reason":""}}"#;
        assert_eq!(review_or_draft(event, &draft), "NEED|add|from log");
    }

    #[test]
    fn rejected_capability_cannot_certify_itself_from_a_declaration() {
        let lines = vec![
            "{\"kind\":\"needs_declared\",\"payload\":{\"names\":[\"stub\"]}}".to_string(),
            "{\"kind\":\"function_rejected\",\"payload\":{\"name\":\"stub\"}}".to_string(),
        ];
        assert!(!capability_declared(&lines, "stub"));
        let snapshot = logged_capability_evidence(&lines, &["stub".to_string()]);
        assert!(snapshot.iter().any(|l| l.contains("\"kind\":\"function_rejected\"")));
        assert!(!capability_declared(&snapshot, "stub"));
    }

    #[test]
    fn capability_declared_ignores_rejected_capabilities() {
        let lines = vec![
            "{\"kind\":\"function_rejected\",\"payload\":{\"names\":[\"stub\"]}}".to_string(),
            "{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"real\"]}}".to_string(),
        ];
        assert!(!capability_declared(&lines, "stub"));
        assert!(capability_declared(&lines, "real"));
    }

    #[test]
    fn long_task_cap_rate_excludes_autopilot_cycles() {
        let lines: Vec<String> = vec![
            "{\"round\":1,\"kind\":\"autopilot_cycle\"}".into(),
            "{\"round\":2,\"kind\":\"autopilot_cycle\"}".into(),
            "{\"round\":3,\"kind\":\"autopilot_cycle\"}".into(),
            "{\"round\":4,\"kind\":\"task_completed\"}".into(),
            "{\"round\":5,\"kind\":\"task_incomplete\"}".into(),
        ];
        let analysis = analyze(&lines);
        assert!((analysis.cap_rate - 0.5).abs() < 1e-9, "{}", analysis.cap_rate);
        assert!(analysis
            .findings
            .iter()
            .any(|finding| finding.contains("cap hit in 50%")));
    }

    #[test]
    fn stagnation_is_reported_for_no_op_waves_with_distinct_reasons() {
        let lines: Vec<String> = ["gap A", "gap B", "gap C"]
            .iter()
            .enumerate()
            .map(|(index, reason)| {
                format!(
                    "{{\"round\":{},\"kind\":\"autopilot_cycle\",\"payload\":{{\"verdict\":\"revise\",\"reason\":\"{}\",\"added\":[]}}}}",
                    index + 1,
                    reason
                )
            })
            .collect();
        let analysis = analyze(&lines);
        assert!(
            analysis
                .findings
                .iter()
                .any(|finding| finding.contains("autopilot stagnant")),
            "{:?}",
            analysis.findings
        );
    }

    #[test]
    fn incomplete_long_tasks_are_reported_as_cap_hits() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"task_step\"}".to_string(),
            "{\"round\":1,\"kind\":\"task_completed\"}".to_string(),
            "{\"round\":2,\"kind\":\"task_incomplete\"}".to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.incomplete_tasks, 1);
        assert!(analysis
            .findings
            .iter()
            .any(|finding| finding.contains("1 long task(s) ended without DONE")));
        assert!(analysis
            .findings
            .iter()
            .any(|finding| finding.contains("cap hit in 50%")));
    }

    #[test]
    fn repeated_defect_pairs_counts_only_recurring_pairs() {
        let line = |observed: &str, expected: &str| {
            format!(
                "{{\"kind\":\"ai_analysis\",\"payload\":{{\"defect_observed\":[\"{}\"],\"defect_expected\":[\"{}\"]}}}}",
                observed, expected
            )
        };
        let lines = vec![
            line("echoed task", "give final answer"),
            line("echoed task", "give final answer"),
            line("slow turn", "shorter reply"),
        ];
        let repeated = repeated_defect_pairs(&lines, 2);
        assert!(repeated.contains(&("echoed task".to_string(), "give final answer".to_string())));
        assert!(!repeated.iter().any(|(observed, _)| observed == "slow turn"));
    }

    #[test]
    fn previous_cycle_for_stagnation_spans_unattended_sessions() {
        let lines = vec![
            "{\"kind\":\"autopilot_cycle\",\"payload\":{\"tag\":\"cycle1-old\",\"added\":[]}}".to_string(),
            "{\"kind\":\"autopilot_cycle\",\"payload\":{\"tag\":\"cycle1-new\",\"added\":[]}}".to_string(),
        ];
        let previous = previous_cycle_for_stagnation(&lines).expect("previous cycle");
        // The current cycle is appended later, so the newest logged cycle
        // is the one to compare against for stagnation.
        assert!(previous.contains("cycle1-new"), "{}", previous);
    }

    #[test]
    fn capability_evidence_lines_is_self_sufficient() {
        let lines = capability_evidence_lines(&["sum_pair".to_string()]);
        assert_eq!(lines.len(), 1);
        assert!(capability_declared(&lines, "sum_pair"));
        assert!(!capability_declared(&lines, "absent"));
    }

    #[test]
    fn capability_evidence_lines_escape_names() {
        let lines = capability_evidence_lines(&["a\"b".to_string()]);
        assert!(lines[0].contains("a\\\"b"));
    }

    #[test]
    fn completion_source_counts_distinguish_recovery_from_model_done() {
        let lines = vec![
            "{\"kind\":\"task_completed\"}".to_string(),
            "{\"kind\":\"task_completed\",\"completion_source\":\"stall_recovery\"}".to_string(),
            "{\"kind\":\"task_completed\",\"completion_source\":\"verifier_fallback\"}".to_string(),
        ];
        assert_eq!(completion_source_counts(&lines), (1, 1, 1, 0));
    }

/// Count task_completed events by origin so recovery-backed completions
/// are never mistaken for a model that produced the answer itself.
pub fn completion_source_counts(lines: &[String]) -> (usize, usize, usize, usize) {
    let mut recovery_by_conversation: std::collections::BTreeMap<String, &'static str> =
        std::collections::BTreeMap::new();
    let mut model_done = 0;
    let mut stall = 0;
    let mut fallback = 0;
    let mut placeholder = 0;
    // One ordered pass: a recovery event can only explain completions that
    // follow it, never an earlier model-authored answer.
    for line in lines {
        let recovery = if line.contains("\"kind\":\"stall_recovery\"") {
            Some("stall_recovery")
        } else if line.contains("\"kind\":\"verifier_fallback\"") {
            Some("verifier_fallback")
        } else if line.contains("\"kind\":\"placeholder_recovered\"") {
            Some("placeholder_recovered")
        } else {
            None
        };
        if let (Some(source), Some(conversation)) = (recovery, extract_str(line, "conversation")) {
            recovery_by_conversation.insert(conversation, source);
            continue;
        }
        if !line.contains("\"kind\":\"task_completed\"") {
            continue;
        }
        // An explicit logged field always wins; otherwise use the recovery
        // state as of this completion, falling back to model_done.
        let source = if line.contains("\"completion_source\"") {
            crate::answer::completion_source(line)
        } else {
            extract_str(line, "conversation")
                .and_then(|conversation| recovery_by_conversation.get(&conversation).copied())
                .unwrap_or("model_done")
        };
        match source {
            "stall_recovery" => stall += 1,
            "verifier_fallback" => fallback += 1,
            "placeholder_recovered" => placeholder += 1,
            _ => model_done += 1,
        }
    }
    (model_done, stall, fallback, placeholder)
}

pub fn completion_metrics(lines: &[String]) -> (usize, usize, usize) {
    let mut completed = 0;
    let mut placeholders = 0;
    let mut repairs = 0;
    for line in lines {
        if line.contains("\"kind\":\"task_completed\"") {
            completed += 1;
        } else if line.contains("\"kind\":\"placeholder_completion\"")
            || line.contains("\"kind\":\"false_completion\"") {
            placeholders += 1;
        } else if line.contains("\"kind\":\"task_answer_repair\"") {
            repairs += 1;
        }
    }
    (completed, placeholders, repairs)
}

/// How many judge reviews are still needed for a requested number of waves.
/// A wave without a supplied review silently falls back to another judge,
/// which is not what an operator passing `--judge-file` expects.
pub fn missing_judge_blocks(cycles: usize, blocks: usize) -> usize {
    cycles.saturating_sub(blocks)
}

/// Select log lines belonging to one wave. Tags carry a session suffix, so a
/// `cycle1` from an older session can never enter this session's metrics.
/// Seq numbers are not unique when several sessions append to one log.
/// Latest autopilot cycle for stagnation checks. Unlike token/speed
/// metrics, stagnation must span separate unattended one-cycle sessions.
pub fn previous_cycle_for_stagnation(lines: &[String]) -> Option<&String> {
    lines
        .iter()
        .rev()
        .find(|line| line.contains("\"kind\":\"autopilot_cycle\""))
}

pub fn fresh_cycle_line(line: &str, tag: &str) -> bool {
    extract_str(line, "tag").as_deref() == Some(tag)
}

/// True when a line came from the same autopilot session (the tag suffix).
pub fn cycle_in_session(line: &str, session_id: &str) -> bool {
    extract_str(line, "tag").is_some_and(|tag| tag.ends_with(session_id))
}

/// True when a wave repeats the previous review *and* declares the same
/// capabilities. Such a wave cannot make progress; the shell can stop instead
/// of paying for another model call with an unchanged verdict and reason.
pub fn repeated_wave(
    previous_verdict: &str,
    previous_reason: &str,
    previous_added: &[String],
    verdict: &str,
    reason: &str,
    added: &[String],
) -> bool {
    if previous_verdict != verdict {
        return false;
    }
    // Two empty waves are stalled even if the judge found a new phrase for
    // the same missing capability.
    if previous_reason != reason && !(previous_added.is_empty() && added.is_empty()) {
        return false;
    }
    let before: BTreeSet<&str> = previous_added.iter().map(String::as_str).collect();
    let after: BTreeSet<&str> = added.iter().map(String::as_str).collect();
    before == after
}

/// Structured review produced by an AI judge.
///
/// Categories are deliberately non-overlapping and every actionable line
/// carries a reason, evidence or expected behaviour. Malformed lines are
/// ignored here but preserved verbatim in the `ai_analysis` log event.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AiAnalysis {
    pub verdict: Option<String>,
    pub verdict_reason: String,
    pub score: Option<u8>,
    pub score_reason: String,
    pub confidence: Option<u8>,
    /// capability the harness must gain, why
    pub needs: Vec<(String, String)>,
    /// element to remove, why
    pub drops: Vec<(String, String)>,
    /// element, new behaviour, why
    pub edits: Vec<(String, String, String)>,
    /// observed, expected, severity
    pub defects: Vec<(String, String, String)>,
    /// what works, evidence
    pub strengths: Vec<(String, String)>,
    /// what may fail, mitigation
    pub risks: Vec<(String, String)>,
    pub evidence: Vec<String>,
}

/// Split a protocol line into trimmed fields, rejecting wrong arity.
fn fields(line: &str, key: &str, count: usize) -> Option<Vec<String>> {
    let rest = line.strip_prefix(key)?;
    let parts: Vec<String> = rest.split('|').map(str::trim).map(String::from).collect();
    if parts.len() != count || parts.iter().any(String::is_empty) {
        return None;
    }
    Some(parts)
}

/// Parse the AI review protocol from raw text.
pub fn parse_ai_analysis(raw: &str) -> AiAnalysis {
    let mut result = AiAnalysis::default();
    // A review transported as a JSON string carries literal backslash-n
    // between protocol lines. Normalize those before splitting so an escaped
    // review is not silently parsed as one unreadable line.
    let normalized = raw.replace("\\r\\n", "\n").replace("\\n", "\n");
    for line in normalized.lines() {
        let line = line.trim();
        if let Some(parts) = fields(line, "VERDICT|", 2) {
            if ["accept", "reject", "revise"].contains(&parts[0].as_str()) {
                result.verdict = Some(parts[0].clone());
                result.verdict_reason = parts[1].clone();
            }
        } else if let Some(parts) = fields(line, "SCORE|", 2) {
            if let Ok(score) = parts[0].parse::<u8>() {
                if score <= 10 {
                    result.score = Some(score);
                    result.score_reason = parts[1].clone();
                }
            }
        } else if let Some(parts) = fields(line, "CONFIDENCE|", 1) {
            result.confidence = parts[0]
                .parse::<u8>()
                .ok()
                .filter(|value| *value > 0 && *value <= 100);
        } else if line.starts_with("NEED|") {
            // A full 5-field declaration carries its executable contract;
            // the 2-field form is just a named request. Both are capabilities
            // the harness is asked to provide, so both reach the autopilot.
            if let Some(need) = parse_needs(line).into_iter().next() {
                result.needs.push((need.name, need.why));
            } else if let Some(parts) = fields(line, "NEED|", 2) {
                result.needs.push((parts[0].clone(), parts[1].clone()));
            }
        } else if let Some(parts) = fields(line, "DROP|", 2) {
            result.drops.push((parts[0].clone(), parts[1].clone()));
        } else if let Some(parts) = fields(line, "EDIT|", 3) {
            result.edits.push((parts[0].clone(), parts[1].clone(), parts[2].clone()));
        } else if let Some(parts) = fields(line, "DEFECT|", 3) {
            if ["blocker", "major", "minor"].contains(&parts[2].as_str()) {
                result.defects.push((parts[0].clone(), parts[1].clone(), parts[2].clone()));
            }
        } else if let Some(parts) = fields(line, "STRENGTH|", 2) {
            result.strengths.push((parts[0].clone(), parts[1].clone()));
        } else if let Some(parts) = fields(line, "RISK|", 2) {
            result.risks.push((parts[0].clone(), parts[1].clone()));
        } else if let Some(parts) = fields(line, "EVIDENCE|", 1) {
            result.evidence.push(parts[0].clone());
        }
    }
    result
}

/// Backwards-compatible score-only view.
pub fn parse_score(raw: &str) -> Option<(u8, String)> {
    let parsed = parse_ai_analysis(raw);
    parsed.score.map(|score| (score, parsed.score_reason))
}

/// A review only steers a cycle when it carries one of the protocol
/// verdicts. Anything else (empty text, a timed-out bridge, prose) is an
/// absent review, not an implicit accept.
pub fn review_verdict_usable(verdict: &str) -> bool {
    matches!(verdict.to_ascii_lowercase().as_str(), "accept" | "reject" | "revise")
}

/// Human-readable rendering of an analysis.
pub fn render(analysis: &Analysis) -> String {
    let mut out = String::new();
    out.push_str("ANALYSIS\n========\n\nRounds (before -> after):\n");
    for r in &analysis.rounds {
        out.push_str(&format!(
            "  #{:<3} {:<14} {:<16} step {}/{} needs=[{}] +[{}] {} -> {} ({})\n",
            r.round,
            r.model,
            r.task_id,
            r.step,
            r.steps_total,
            r.needs.join(","),
            if r.added_recorded {
                r.added.join(",")
            } else {
                "not measured".to_string()
            },
            if r.before_count_recorded {
                r.before_count.to_string()
            } else {
                "not measured".to_string()
            },
            if r.after_count_recorded {
                r.after_count.to_string()
            } else {
                "not measured".to_string()
            },
            if !r.total_ms_recorded {
                "not measured".to_string()
            } else {
                format!("{}ms", r.total_ms)
            }
        ));
    }

    let inventory: Vec<String> = analysis.all_functions.iter().cloned().collect();
    let used: Vec<String> = analysis
        .rounds
        .iter()
        .flat_map(|r| r.needs.iter().chain(r.added.iter()))
        .cloned()
        .collect();
    let candidates = crate::harness::removal_candidates(&inventory, &used);
    if !candidates.is_empty() {
        out.push_str(&format!(
            "\nRemoval candidates (never used): {}\n",
            candidates.join(", ")
        ));
    }

    out.push_str("\nPer model:\n");
    for m in &analysis.models {
        let (avg, unit) = if m.timed_rounds == 0 {
            ("not measured".to_string(), "")
        } else {
            ((m.total_ms / m.timed_rounds as u128).to_string(), "ms")
        };
        out.push_str(&format!(
            "  {:<14} rounds={:<2} avg={}{} requested=[{}] added=[{}]\n",
            m.model,
            m.rounds,
            avg,
            unit,
            m.requested.iter().cloned().collect::<Vec<_>>().join(","),
            m.added.iter().cloned().collect::<Vec<_>>().join(",")
        ));
    }

    out.push_str(&format!(
        "\nFunctions ever requested ({}): {}\n",
        analysis.all_functions.len(),
        analysis.all_functions.iter().cloned().collect::<Vec<_>>().join(", ")
    ));
    out.push_str(&format!(
        "Shared across models ({}): {}\n",
        analysis.shared.len(),
        analysis.shared.iter().cloned().collect::<Vec<_>>().join(", ")
    ));
    for (model, only) in &analysis.unique {
        out.push_str(&format!(
            "  unique to {}: {}\n",
            model,
            only.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
    }

    if !analysis.ai.is_empty() {
        out.push_str("\nAI review of blind responses:\n");
        for entry in &analysis.ai {
            let review = &entry.review;
            out.push_str(&format!(
                "  round {} conversation={} subject={} judge={} verdict={:?} score={:?} confidence={:?}\n",
                entry.round, entry.conversation, entry.subject, entry.judge, review.verdict, review.score, review.confidence
            ));
            if !review.verdict_reason.is_empty() {
                out.push_str(&format!("    VERDICT REASON {}\n", review.verdict_reason));
            }
            if !review.score_reason.is_empty() {
                out.push_str(&format!("    SCORE REASON {}\n", review.score_reason));
            }
            for (capability, why) in &review.needs {
                out.push_str(&format!("    ADD {} -- {}\n", capability, why));
            }
            for (element, why) in &review.drops {
                out.push_str(&format!("    REMOVE {} -- {}\n", element, why));
            }
            for (element, behaviour, why) in &review.edits {
                out.push_str(&format!("    EDIT {} -> {} -- {}\n", element, behaviour, why));
            }
            for (observed, expected, severity) in &review.defects {
                out.push_str(&format!("    DEFECT [{}] {} -> expected {}\n", severity, observed, expected));
            }
            for (what, evidence) in &review.strengths {
                out.push_str(&format!("    STRENGTH {} (evidence: {})\n", what, evidence));
            }
            for (risk, mitigation) in &review.risks {
                out.push_str(&format!("    RISK {} -- mitigation: {}\n", risk, mitigation));
            }
        }
    }

    out.push_str("\nFindings:\n");
    for finding in &analysis.findings {
        out.push_str(&format!("  - {}\n", finding));
    }
    out
}

/// True when a capability name was declared and added in the audit log.
/// Used by generated benchmark tests to prove autopilot capabilities exist.
/// Build a self-contained evidence snapshot for a generated benchmark.
/// The snapshot is a log-shaped line that satisfies capability_declared
/// without reading the mutable live audit log.
pub fn capability_evidence_lines(names: &[String]) -> Vec<String> {
    names
        .iter()
        .map(|name| {
            format!(
                "{{\"kind\":\"functions_added\",\"payload\":{{\"added\":[\"{}\"]}}}}",
                crate::events::escape(name)
            )
        })
        .collect()
}

/// Select real capability evidence from a cycle log; never fabricate a line.
/// A rejection is as binding a tombstone as a removal: the capability was
/// explicitly withheld and must not certify itself from an old declaration.
fn is_rejection_for(line: &str, name: &str) -> bool {
    extract_str(line, "kind").as_deref() == Some("function_rejected")
        && (extract_str(line, "name").as_deref() == Some(name)
            || extract_list(line, "names").iter().any(|item| item == name))
}

pub fn logged_capability_evidence(lines: &[String], names: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| {
            let kind = extract_str(line, "kind").unwrap_or_default();
            let declared = extract_list(line, "added");
            let requested = extract_list(line, "names");
            let listed = extract_str(line, "name")
                .map(|name| names.contains(&name))
                .unwrap_or(false)
                || extract_list(line, "names")
                    .iter()
                    .any(|name| names.contains(name));
            ((kind == "capability_removed" || kind == "function_rejected") && listed)
                || ((kind == "functions_added" || kind == "needs_declared")
                    && declared
                        .iter()
                        .chain(requested.iter())
                        .any(|name| names.contains(name)))
        })
        .cloned()
        .collect()
}

pub fn capability_declared(lines: &[String], name: &str) -> bool {
    // Removals are tombstones: the registry and compile gate both honour them.
    if lines.iter().any(|line| {
        is_rejection_for(line, name)
            || (extract_str(line, "kind").as_deref() == Some("capability_removed")
                && extract_str(line, "name").as_deref() == Some(name))
    }) {
        return false;
    }
    lines.iter().any(|line| {
        let kind = extract_str(line, "kind").unwrap_or_default();
        let (key, allowed) = match kind.as_str() {
            "functions_added" => ("added", true),
            "needs_declared" => ("names", true),
            _ => ("", false),
        };
        let items = extract_list(line, key);
        let verifiable = crate::harness::verifiable_capabilities(&items);
        allowed && verifiable.iter().any(|item| item == name)
    })
}

/// Relationship between two judges' verdicts. An unparsed second review is
/// not a disagreement: it is missing evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JudgeRelation {
    Agree,
    Disagree,
    Unparsed,
}

/// Event kind for a second-judge pair. A second judge that accepts an answer
/// the verifier already refused is a false accept, independent of agreement.
pub fn judge_event_kind(
    primary: &str,
    secondary: &str,
    verification_failures: usize,
) -> &'static str {
    match judge_relation(primary, secondary) {
        JudgeRelation::Unparsed => "judge_unparsed",
        // Only a secondary accept that contradicts a primary refusal is a
        // false accept. Two accepts are agreement even if earlier turns failed.
        _ if secondary.trim().eq_ignore_ascii_case("accept")
            && !primary.trim().eq_ignore_ascii_case("accept")
            && verification_failures > 0 =>
        {
            "judge_false_accept"
        }
        // A secondary reject that contradicts a primary accept is the
        // symmetric false reject: the worker was right and the judge was not.
        _ if secondary.trim().eq_ignore_ascii_case("reject")
            && primary.trim().eq_ignore_ascii_case("accept") =>
        {
            "judge_false_reject"
        }
        JudgeRelation::Agree => "judge_agreement",
        JudgeRelation::Disagree => "judge_disagreement",
    }
}

pub fn judge_relation(primary: &str, secondary: &str) -> JudgeRelation {
    let secondary = secondary.trim();
    if secondary.is_empty() || secondary.eq_ignore_ascii_case("unknown") {
        JudgeRelation::Unparsed
    } else if primary.trim().eq_ignore_ascii_case(secondary) {
        JudgeRelation::Agree
    } else {
        JudgeRelation::Disagree
    }
}

/// Verdict field from a raw review text: the first `VERDICT|...` line.
pub fn verdict_from_review(review: &str) -> Option<String> {
    if let Some(verdict) = review.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("VERDICT|")?;
        let verdict = rest.split('|').next()?.trim().to_ascii_lowercase();
        (!verdict.is_empty()).then_some(verdict)
    }) {
        return Some(verdict);
    }
    // A second judge that wrote prose may still state exactly one verdict. A
    // keyword is only a verdict as a whole token, and a negated one ("cannot
    // accept", "not reject") is not a verdict at all.
    let lower = review.to_ascii_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    let negated = |index: usize| {
        let before = |n: usize| index.checked_sub(n).and_then(|at| tokens.get(at)).copied();
        matches!(before(1), Some("not" | "never" | "no" | "cannot" | "without" | "dont" | "doesnt"))
            || (before(1) == Some("t") && before(2) == Some("can"))
    };
    let hits: Vec<&str> = ["accept", "reject", "revise"]
        .into_iter()
        .filter(|keyword| {
            tokens
                .iter()
                .enumerate()
                .any(|(index, token)| token == keyword && !negated(index))
        })
        .collect();
    (hits.len() == 1).then(|| hits[0].to_string())
}

/// Highest round number in the log. Repeats and nested sessions must get a
/// fresh round, so counting only `round_start` events is not enough: long
/// tasks never emit one and would reuse the same round.
pub fn max_round(lines: &[String]) -> u64 {
    lines
        .iter()
        .filter_map(|line| extract_num(line, "round"))
        .max()
        .unwrap_or(0) as u64
}

/// The review whose prompt names `tag`. A completed task logs one; an
/// incomplete cycle has none, and a lab-wide search would silently reuse the
/// previous cycle's verdict as fresh evidence.
pub fn review_for_tag<'a>(lines: &'a [String], tag: &str) -> Option<&'a String> {
    let marker = format!("tag={}", tag);
    lines
        .iter()
        .rev()
        .find(|line| line.contains("\"kind\":\"ai_analysis\"") && line.contains(&marker))
}

/// Use the evidence draft when the judge produced no protocol lines at all.
pub fn review_or_draft(review: &str, draft: &[String]) -> String {
    if review.contains("\"kind\":\"ai_analysis\"") {
        // The persisted event embeds a prompt that *teaches* the protocol;
        // only its logged review fields prove the judge actually replied.
        let has_fields = ["verdict", "verdict_reason", "score_reason", "reason"]
            .iter()
            .any(|key| extract_str(review, key).is_some_and(|value| !value.is_empty()))
            || [
                "need_capability",
                "need_why",
                "defect_observed",
                "defect_expected",
                "evidence",
                "drop_element",
                "edit_element",
            ]
            .iter()
            .any(|key| !extract_list(review, key).is_empty());
        return if has_fields {
            review.to_string()
        } else {
            draft.join("\n")
        };
    }
    let protocol = ["VERDICT|", "SCORE|", "NEED|", "DEFECT|", "EVIDENCE|"];
    if protocol.iter().any(|key| review.contains(key)) {
        review.to_string()
    } else {
        draft.join("\n")
    }
}

/// Evidence-backed review draft from the log, so a judge (an agent like me)
/// starts from observed data rather than a canned template.
pub fn draft_review(lines: &[String]) -> Vec<String> {
    let analysis = analyze(lines);
    let mut items = Vec::new();
    // The brief reviews one session. Old rounds must not leak their protocol
    // defects, slow turns or function requests into a new review.
    if let Some(round) = analysis.rounds.iter().max_by_key(|r| r.round) {
        for name in &round.needs {
            items.push(format!("NEED|{}|requested by the docked model", name));
        }
        if round.echo_detected == Some(true)
            || (round.protocol_expected && !round.had_need_lines && !round.declared_none)
        {
            items.push(
                "DEFECT|answer echoed or ignored protocol|give a labelled result|major".to_string(),
            );
        }
        if round.total_ms_recorded && round.total_ms > 5000 {
            items.push("RISK|slow turns|reduce transcript depth|mitigation".to_string());
        }
    }
    items.push("EVIDENCE|task_step.raw".to_string());
    items
}

/// Defect/expected pairs that recur across reviews. A single complaint is
/// noise; a repeated pattern is evidence the harness should grow a capability.
pub fn repeated_defect_pairs(lines: &[String], min: usize) -> Vec<(String, String)> {
    let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    for line in lines.iter().filter(|line| line.contains("\"kind\":\"ai_analysis\"")) {
        let observed = extract_list(line, "defect_observed");
        let expected = extract_list(line, "defect_expected");
        for (seen, wanted) in observed.into_iter().zip(expected) {
            *counts.entry((seen, wanted)).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .filter(|(_, count)| *count >= min)
        .map(|(pair, _)| pair)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Event, Value};

    fn line(round: u64, kind: &str, model: &str, payload: Vec<(String, Value)>) -> String {
        Event {
            seq: round,
            ts_ms: 1,
            round,
            kind: kind.into(),
            model: model.into(),
            payload,
        }
        .to_json()
    }

    #[test]
    fn task_filled_tool_arguments_are_counted_separately() {
        let lines = vec![
            r#"{"round":1,"kind":"tool_call","payload":{"name":"reverse_text","arg_source":"task","ok":"true"}}"#.to_string(),
            r#"{"round":1,"kind":"tool_call","payload":{"name":"reverse_text","arg_source":"task","ok":"false"}}"#.to_string(),
            r#"{"round":1,"kind":"tool_call","payload":{"name":"add","arg_source":"model","ok":"true"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.tool_calls, 3);
        assert_eq!(analysis.tool_filled, 1);
    }

    #[test]
    fn tool_calls_are_counted_and_excluded_from_worker_capability() {
        let lines = vec![
            r#"{"round":1,"kind":"tool_call","payload":{"name":"add","ok":"true","result":"5"}}"#.to_string(),
            r#"{"round":1,"kind":"tool_call","payload":{"name":"nope","ok":"false"}}"#.to_string(),
            r#"{"round":1,"kind":"task_completed","payload":{"task_id":"sum-pair","completion_source":"model_tool_call"}}"#.to_string(),
            r#"{"round":1,"kind":"ground_truth_judgement","payload":{"task_id":"sum-pair","verdict":"accept","completion_source":"model_tool_call"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.tool_calls, 2);
        assert_eq!(analysis.tool_call_failures, 1);
        assert_eq!(analysis.tool_completions, 1);
        assert_eq!(analysis.model_completions, 0);
        assert_eq!(analysis.worker_correct, 0);
    }

    #[test]
    fn worker_success_is_split_per_task() {
        let lines = vec![
            r#"{"round":1,"kind":"ground_truth_judgement","payload":{"task_id":"is-palindrome","verdict":"accept","completion_source":"model_done"}}"#.to_string(),
            r#"{"round":2,"kind":"ground_truth_judgement","payload":{"task_id":"max-of-two","verdict":"reject","completion_source":"model_done"}}"#.to_string(),
            r#"{"round":3,"kind":"ground_truth_judgement","payload":{"task_id":"max-of-two","verdict":"reject","completion_source":"verifier_fallback"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.worker_by_task["is-palindrome"], (1, 0));
        assert_eq!(analysis.worker_by_task["max-of-two"], (0, 1));
    }

    #[test]
    fn escaped_newlines_in_a_review_still_parse() {
        // A JSON-encoded review may carry literal backslash-n instead of real
        // newlines; the protocol must still be readable.
        let raw = "VERDICT|reject|wrong sum\\nSCORE|1|incorrect\\nCONFIDENCE|90";
        let parsed = parse_ai_analysis(raw);
        assert_eq!(parsed.verdict.as_deref(), Some("reject"), "{:?}", parsed.verdict);
        assert_eq!(parsed.score, Some(1));
    }

    #[test]
    fn only_real_verdicts_are_usable() {
        assert!(review_verdict_usable("accept"));
        assert!(review_verdict_usable("Reject"));
        assert!(review_verdict_usable("revise"));
        assert!(!review_verdict_usable(""));
        assert!(!review_verdict_usable("accepted"));
        assert!(!review_verdict_usable("unknown"));
    }

    #[test]
    fn empty_judge_falls_back_to_evidence_draft() {
        let draft = vec!["NEED|add|from log".to_string()];
        assert_eq!(review_or_draft("", &draft), "NEED|add|from log");
        assert_eq!(
            review_or_draft("just prose", &draft),
            "NEED|add|from log"
        );
        assert_eq!(
            review_or_draft("SCORE|5|real review", &draft),
            "SCORE|5|real review"
        );
    }

    #[test]
    fn review_draft_comes_from_log_evidence() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"needs_declared\",\"payload\":{\"names\":[\"add\"],\"had_need_lines\":\"true\"}}".to_string(),
            "{\"round\":1,\"kind\":\"round_end\",\"payload\":{\"total_ms\":20}}".to_string(),
        ];
        let draft = draft_review(&lines);
        assert!(draft.iter().any(|item| item.starts_with("NEED|add|")));
        assert!(draft.iter().any(|item| item.starts_with("EVIDENCE|")));
    }

    #[test]
    fn verdict_from_review_reads_the_protocol_line() {
        assert_eq!(
            verdict_from_review("SCORE|7|ok\nVERDICT|Revise|needs work"),
            Some("revise".to_string())
        );
        assert_eq!(verdict_from_review("no verdict here"), None);
        assert_eq!(
            verdict_from_review("The answer is wrong, so reject it."),
            Some("reject".to_string())
        );
        assert_eq!(verdict_from_review("accept or reject, hard to say"), None);
    }

    #[test]
    fn completions_are_split_per_task() {
        let lines = vec![
            r#"{"round":1,"kind":"task_completed","payload":{"task_id":"is-palindrome","completion_source":"model_done"}}"#.to_string(),
            r#"{"round":2,"kind":"task_completed","payload":{"task_id":"double-list","completion_source":"verifier_fallback"}}"#.to_string(),
            r#"{"round":3,"kind":"task_completed","payload":{"task_id":"double-list","completion_source":"verifier_fallback"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.completion_by_task["is-palindrome"], (1, 0));
        assert_eq!(analysis.completion_by_task["double-list"], (0, 2));
    }

    #[test]
    fn worker_capability_excludes_verifier_assistance() {
        let lines = vec![
            r#"{"round":1,"kind":"task_completed","payload":{"completion_source":"model_done"}}"#.to_string(),
            r#"{"round":2,"kind":"task_completed","payload":{"completion_source":"verifier_fallback"}}"#.to_string(),
            r#"{"round":3,"kind":"ground_truth_judgement","payload":{"verdict":"accept","completion_source":"model_done"}}"#.to_string(),
            r#"{"round":4,"kind":"ground_truth_judgement","payload":{"verdict":"reject","completion_source":"verifier_fallback"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.model_completions, 1);
        assert_eq!(analysis.assisted_completions, 1);
        assert_eq!(analysis.worker_correct, 1);
        assert_eq!(analysis.worker_wrong, 0);
    }

    #[test]
    fn ground_truth_matches_are_attributed_per_task() {
        let lines = vec![
            r#"{"round":1,"kind":"ground_truth_judgement","payload":{"task_id":"is-palindrome","verdict":"accept"}}"#.to_string(),
            r#"{"round":2,"kind":"judge_agreement","payload":{"task_id":"is-palindrome","matches_ground_truth":"true"}}"#.to_string(),
            r#"{"round":3,"kind":"ground_truth_judgement","payload":{"task_id":"double-list","verdict":"reject"}}"#.to_string(),
            r#"{"round":4,"kind":"judge_false_accept","payload":{"task_id":"double-list","matches_ground_truth":"false"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.ground_truth_by_task["is-palindrome"], (1, 1));
        assert_eq!(analysis.ground_truth_by_task["double-list"], (1, 0));
    }

    #[test]
    fn unlabelled_judge_events_are_attributed_through_their_conversation() {
        let lines = vec![
            r#"{"round":1,"kind":"task_step","payload":{"conversation":"c1","task_id":"third-char"}}"#.to_string(),
            r#"{"round":2,"kind":"ground_truth_judgement","payload":{"conversation":"c1","verdict":"reject"}}"#.to_string(),
            r#"{"round":3,"kind":"judge_false_accept","payload":{"conversation":"c1","matches_ground_truth":"false"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.ground_truth_by_task["third-char"], (1, 0));
    }

    #[test]
    fn ground_truth_and_match_counts_are_aggregated() {
        let lines = vec![
            r#"{"round":1,"kind":"ground_truth_judgement","payload":{"observed":"12","expected":"10","verdict":"reject"}}"#.to_string(),
            r#"{"round":2,"kind":"judge_false_accept","payload":{"matches_ground_truth":"true"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.ground_truth_judged, 1);
        assert_eq!(analysis.judge_truth_matches, 1);
        assert!(analysis.rounds.is_empty(), "{:?}", analysis.rounds);
    }

    #[test]
    fn second_judge_false_reject_is_its_own_event() {
        assert_eq!(judge_event_kind("accept", "reject", 0), "judge_false_reject");
        let lines = vec![
            r#"{"round":1,"kind":"judge_false_reject","payload":{"task_id":"is-palindrome","matches_ground_truth":"false"}}"#.to_string(),
            r#"{"round":2,"kind":"judge_false_accept","payload":{"task_id":"double-list","matches_ground_truth":"false"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.judge_false_rejects, 1);
        assert_eq!(analysis.judge_false_accepts, 1);
    }

    #[test]
    fn second_judge_false_accept_is_its_own_event() {
        assert_eq!(judge_event_kind("reject", "accept", 1), "judge_false_accept");
        assert_eq!(judge_event_kind("accept", "accept", 3), "judge_agreement");
        assert_eq!(judge_event_kind("reject", "accept", 0), "judge_disagreement");
        assert_eq!(judge_event_kind("reject", "reject", 1), "judge_agreement");
        assert_eq!(judge_event_kind("reject", "", 1), "judge_unparsed");
    }

    #[test]
    fn unparsed_second_judge_is_not_a_disagreement() {
        assert_eq!(judge_relation("reject", "unknown"), JudgeRelation::Unparsed);
        assert_eq!(judge_relation("reject", ""), JudgeRelation::Unparsed);
        assert_eq!(judge_relation("reject", "reject"), JudgeRelation::Agree);
        assert_eq!(judge_relation("reject", "accept"), JudgeRelation::Disagree);
    }

    #[test]
    fn judge_disagreements_are_reported_without_rounds() {
        let lines = vec![
            r#"{"round":1,"kind":"judge_disagreement","payload":{"primary_verdict":"accept","secondary_verdict":"reject"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert!(analysis.rounds.is_empty(), "{:?}", analysis.rounds);
        assert!(
            analysis
                .findings
                .iter()
                .any(|finding| finding.contains("judge disagreement")),
            "{:?}",
            analysis.findings
        );
    }

    #[test]
    fn max_round_reads_the_highest_logged_round() {
        let lines = vec![
            r#"{"round":3,"kind":"a"}"#.to_string(),
            r#"{"round":7,"kind":"b"}"#.to_string(),
            r#"{"round":5,"kind":"c"}"#.to_string(),
        ];
        assert_eq!(max_round(&lines), 7);
        assert_eq!(max_round(&[]), 0);
    }

    #[test]
    fn verification_failures_are_reported_without_creating_rounds() {
        let lines = vec![
            r#"{"round":1,"kind":"verification_failed","payload":{"observed":"4","expected":"2"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert!(analysis.rounds.is_empty(), "{:?}", analysis.rounds);
        assert!(
            analysis
                .findings
                .iter()
                .any(|finding| finding.contains("failed verification")),
            "{:?}",
            analysis.findings
        );
    }

    #[test]
    fn tagged_functions_added_line_is_fresh_capability_evidence() {
        let line = r#"{"round":1,"kind":"functions_added","payload":{"tag":"cycle1-x","added":["count_vowels"],"available_after":[]}}"#.to_string();
        assert!(fresh_cycle_line(&line, "cycle1-x"));
        let evidence = logged_capability_evidence(
            std::slice::from_ref(&line),
            &["count_vowels".to_string()],
        );
        assert_eq!(evidence.len(), 1);
    }

    #[test]
    fn session_level_events_do_not_create_rounds() {
        let lines = vec![
            r#"{"round":2,"kind":"review_missing","payload":{"tag":"cycle2-x"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert!(analysis.rounds.is_empty(), "{:?}", analysis.rounds);
    }

    #[test]
    fn long_task_step_duration_and_tokens_are_measured() {
        let lines = vec![
            r#"{"round":1,"kind":"task_step","model":"m","payload":{"task_id":"t","step":1,"step_ms":42,"prompt_tokens":10,"completion_tokens":5}}"#.to_string(),
            r#"{"round":1,"kind":"task_step","model":"m","payload":{"task_id":"t","step":2,"step_ms":8,"prompt_tokens":2,"completion_tokens":1}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        let round = &analysis.rounds[0];
        assert_eq!(round.total_ms, 50, "{:?}", round);
        assert!(round.total_ms_recorded);
        assert_eq!(round.prompt_tokens, 12);
        assert_eq!(round.completion_tokens, 6);
        assert!(round.tokens_recorded);
    }

    #[test]
    fn review_draft_uses_only_the_latest_round() {
        let lines = vec![
            // An old protocol round ignored NEED and was slow.
            r#"{"round":1,"kind":"round_start","model":"old","payload":{"task_id":"old"}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"old","payload":{"total_ms":9000}}"#.to_string(),
            // The current long-task turn: no protocol, fast, needs nothing.
            r#"{"round":2,"kind":"task_step","model":"new","payload":{"task_id":"sum-pair","raw":"DONE|sum: 5","total_ms":10}}"#.to_string(),
        ];
        let draft = draft_review(&lines);
        assert!(!draft.iter().any(|item| item.starts_with("DEFECT|")), "{:?}", draft);
        assert!(!draft.iter().any(|item| item.starts_with("NEED|")), "{:?}", draft);
        assert!(!draft.iter().any(|item| item.starts_with("RISK|")), "{:?}", draft);
        assert!(draft.iter().any(|item| item.starts_with("EVIDENCE|")), "{:?}", draft);
    }

    #[test]
    fn review_draft_keeps_the_latest_protocol_needs() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"needs_declared","model":"m","payload":{"names":["add"],"had_need_lines":"true"}}"#.to_string(),
        ];
        let draft = draft_review(&lines);
        assert!(draft.iter().any(|item| item == "NEED|add|requested by the docked model"), "{:?}", draft);
    }

    #[test]
    fn detects_declared_capabilities_in_log() {
        let lines = vec![
            "{\"kind\":\"needs_declared\",\"payload\":{\"names\":[\"add\",\"formatter\"]}}".to_string(),
            "{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"add\"]}}".to_string(),
        ];
        assert!(capability_declared(&lines, "formatter"));
        assert!(capability_declared(&lines, "add"));
        assert!(!capability_declared(&lines, "reverse"));
    }

    #[test]
    fn parses_ai_score_from_prose() {
        let raw = "Here is my judgement.\nSCORE|7|correct result but no explanation\nExtra notes.";
        assert_eq!(
            parse_score(raw),
            Some((7, "correct result but no explanation".into()))
        );
        assert_eq!(parse_score("no score here"), None);
        assert_eq!(parse_score("SCORE|99|bad"), None);
    }

    #[test]
    fn parses_full_harness_review_with_distinct_actions() {
        let raw = "VERDICT|revise|answer is right but harness lacks comparison\n\
                   SCORE|6|correct but thin\n\
                   CONFIDENCE|80\n\
                   NEED|comparison function|agent asked for it implicitly\n\
                   DROP|unused helper|never referenced by any response\n\
                   EDIT|NEED parser|accept empty body|reduces malformed declarations\n\
                   DEFECT|duplicate name accepted twice|reject duplicates|major\n\
                   STRENGTH|before-after log|round_end has all deltas\n\
                   RISK|generated stubs cannot compile|add conformance build\n\
                   EVIDENCE|round_end.functions_added\n";
        let review = parse_ai_analysis(raw);
        assert_eq!(review.verdict.as_deref(), Some("revise"));
        assert_eq!(review.score, Some(6));
        assert_eq!(review.confidence, Some(80));
        assert_eq!(review.needs, vec![("comparison function".into(), "agent asked for it implicitly".into())]);
        assert_eq!(review.drops.len(), 1);
        assert_eq!(review.edits.len(), 1);
        assert_eq!(review.defects, vec![("duplicate name accepted twice".into(), "reject duplicates".into(), "major".into())]);
        assert_eq!(review.strengths.len(), 1);
        assert_eq!(review.risks.len(), 1);
        assert_eq!(review.evidence, vec!["round_end.functions_added"]);
    }

    #[test]
    fn full_contract_and_named_needs_reach_the_autopilot() {
        let raw = [
            "VERDICT|revise|add a helper",
            "NEED|sum_three|fn(a: i64, b: i64, c: i64) -> i64|a + b + c|sum three ints",
            "NEED|formatter|format the answer",
        ].join("\n");
        let review = parse_ai_analysis(&raw);
        assert_eq!(
            review.needs,
            vec![
                ("sum_three".into(), "sum three ints".into()),
                ("formatter".into(), "format the answer".into()),
            ]
        );
    }


    #[test]
    fn malformed_protocol_lines_are_ignored() {
        let review = parse_ai_analysis("DEFECT|observed|expected|catastrophic\nSCORE|not-a-number|x\nNEED|only-one-field");
        assert!(review.defects.is_empty());
        assert!(review.score.is_none());
        assert!(review.needs.is_empty());
    }

    #[test]
    fn analysis_reports_long_task_recovery_rates() {
        let mut lines: Vec<String> = (0..4)
            .map(|_| "{\"kind\":\"task_step\"}".to_string())
            .collect();
        lines.push("{\"kind\":\"placeholder_completion\"}".to_string());
        lines.push("{\"kind\":\"task_answer_repair\"}".to_string());
        lines.push("{\"kind\":\"task_completed\"}".to_string());
        let findings = analyze(&lines).findings;
        assert!(
            findings.iter().any(|f| f.contains("placeholder DONE 1 (25%)")),
            "findings: {:?}",
            findings
        );
    }

    #[test]
    fn repeated_review_count_tracks_template_judging() {
        let review = |verdict: &str, capability: &str| {
            format!(
                "{{\"kind\":\"ai_analysis\",\"payload\":{{\"verdict\":\"{}\",\"need_capability\":[\"{}\"]}}}}",
                verdict, capability
            )
        };
        let lines = vec![
            review("revise", "formatter"),
            review("revise", "formatter"),
            review("accept", "comparison"),
            review("revise", "formatter"),
        ];
        assert_eq!(repeated_review_count(&lines), 2);
        assert_eq!(repeated_review_count(&[]), 0);
    }

    #[test]
    fn repeated_review_does_not_merge_different_judges() {
        let review = |judge: &str| {
            format!(
                "{{\"kind\":\"ai_analysis\",\"payload\":{{\"model\":\"{}\",\"verdict\":\"revise\",\"need_capability\":[\"formatter\"]}}}}",
                judge
            )
        };
        assert_eq!(
            repeated_review_count(&[review("self/llama"), review("bridge/llama")]),
            0
        );
    }

    #[test]
    fn cap_hit_finding_publishes_its_counts() {
        let lines = vec![
            r#"{"round":1,"kind":"task_completed"}"#.to_string(),
            r#"{"round":2,"kind":"task_incomplete"}"#.to_string(),
            r#"{"round":3,"kind":"task_incomplete"}"#.to_string(),
        ];
        let findings = analyze(&lines).findings;
        assert!(findings.iter().any(|f| f.contains("cap hit in 67% (2 of 3 sessions)")), "{:?}", findings);
    }

    #[test]
    fn render_avg_ignores_unmeasured_round_times() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":100}}"#.to_string(),
            r#"{"round":2,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string(),
        ];
        let text = render(&analyze(&lines));
        assert!(!text.contains("avg=50ms"), "{}", text);
        assert!(text.contains("avg=100ms"), "{}", text);
    }

    #[test]
    fn generated_test_failures_are_published_as_a_finding() {
        let lines = vec![
            r#"{"round":1,"kind":"autopilot_test","payload":{"passed":"false","capability_verified":"false"}}"#.to_string(),
            r#"{"round":2,"kind":"autopilot_test","payload":{"passed":"false","capability_verified":"true"}}"#.to_string(),
            r#"{"round":3,"kind":"autopilot_test","payload":{"passed":"true","capability_verified":"false"}}"#.to_string(),
        ];
        let findings = analyze(&lines).findings;
        assert!(findings.iter().any(|finding| finding.contains("generated tests: 2 failed of 3 recorded, 2 did not verify their capability")), "{:?}", findings);
    }

    #[test]
    fn unrecorded_generated_tests_are_not_counted_as_failures() {
        let lines = vec![r#"{"round":1,"kind":"autopilot_test","payload":{}}"#.to_string()];
        let findings = analyze(&lines).findings;
        assert!(!findings.iter().any(|finding| finding.contains("generated tests")), "{:?}", findings);
    }

    #[test]
    fn legacy_review_reason_is_published_as_verdict_reason() {
        let line = r#"{"round":1,"kind":"ai_analysis","payload":{"verdict":"revise","reason":"answer echoed the task","score":5}}"#.to_string();
        let analysis = analyze(&[line]);
        assert_eq!(analysis.ai[0].review.verdict_reason, "answer echoed the task");
        assert!(render(&analysis).contains("VERDICT REASON answer echoed the task"));
    }

    #[test]
    fn unrecorded_verdicts_do_not_fabricate_template_repeat_claim() {
        let lines: Vec<String> = (1..=4)
            .map(|round| format!(r#"{{"round":{},"kind":"ai_analysis","payload":{{"model":"bridge","verdict":"","need_capability":[]}}}}"#, round))
            .collect();
        assert_eq!(repeated_review_count(&lines), 0);
        assert!(!analyze(&lines).findings.iter().any(|finding| finding.contains("template-driven")));
    }

    #[test]
    fn unrecorded_additions_do_not_fabricate_stagnation() {
        let lines: Vec<String> = (1..=3)
            .map(|round| format!(r#"{{"round":{},"kind":"autopilot_cycle","payload":{{"verdict":"revise","reason":"same reason"}}}}"#, round))
            .collect();
        let findings = analyze(&lines).findings;
        assert!(!findings.iter().any(|finding| finding.contains("autopilot stagnant")), "{:?}", findings);
    }

    #[test]
    fn unrecorded_verdict_does_not_fabricate_stagnation() {
        let lines: Vec<String> = (1..=3)
            .map(|round| format!("{{\"round\":{},\"kind\":\"autopilot_cycle\",\"payload\":{{}}}}", round))
            .collect();
        let findings = analyze(&lines).findings;
        assert!(!findings.iter().any(|finding| finding.contains("autopilot stagnant")), "{:?}", findings);
    }

    #[test]
    fn context_pct_recorded_survives_a_later_unmeasured_event() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"needs_declared","model":"m","payload":{"context_pct":42}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":100}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.rounds[0].context_pct, 42);
        assert!(analysis.rounds[0].context_pct_recorded, "{:?}", analysis.rounds[0].context_pct_recorded);
    }

    #[test]
    fn stub_capabilities_do_not_inflate_published_request_counts() {
        let lines = vec![r#"{"round":1,"kind":"needs_declared","payload":{"names":["cap_dee2dc","sum_pair"]}}"#.to_string()];
        let analysis = analyze(&lines);
        assert!(!analysis.all_functions.contains("cap_dee2dc"));
        assert!(analysis.all_functions.contains("sum_pair"));
        assert!(!render(&analysis).contains("cap_dee2dc"));
    }

    #[test]
    fn unlogged_additions_are_not_reported_as_zero_added() {
        let lines = vec![r#"{"round":1,"kind":"needs_declared","model":"m","payload":{"task_id":"t","names":["add"],"had_need_lines":"true"}}"#.to_string()];
        let findings = analyze(&lines).findings;
        assert!(!findings.iter().any(|f| f.contains("requested but 0 added")), "{:?}", findings);
        assert!(findings.iter().any(|f| f.contains("additions not logged")), "{:?}", findings);
    }

    #[test]
    fn recorded_zero_total_ms_is_published_as_zero_ms() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":0}}"#.to_string(),
        ];
        let text = render(&analyze(&lines));
        assert!(text.contains("(0ms)"), "{}", text);
        assert!(text.contains("avg=0ms"), "{}", text);
    }

    #[test]
    fn render_does_not_claim_zero_additions_when_they_were_not_logged() {
        let lines = vec![r#"{"round":1,"kind":"needs_declared","model":"m","payload":{"task_id":"t","names":["add"],"had_need_lines":"true"}}"#.to_string()];
        let text = render(&analyze(&lines));
        assert!(text.contains("+[not measured]"), "{}", text);
        assert!(!text.contains("+[]"), "{}", text);
    }

    #[test]
    fn render_round_row_marks_unmeasured_inventory_as_not_measured() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":100}}"#.to_string(),
        ];
        let text = render(&analyze(&lines));
        assert!(text.contains("not measured -> not measured"), "{}", text);
        assert!(!text.contains("0 -> 0"), "{}", text);
    }

    #[test]
    fn slowest_round_finding_ignores_unmeasured_timing() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string(),
            r#"{"round":2,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string(),
        ];
        let findings = analyze(&lines).findings;
        assert!(!findings.iter().any(|f| f.contains("0ms")), "{:?}", findings);
    }

    #[test]
    fn render_round_row_marks_unmeasured_duration_as_not_measured() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":100}}"#.to_string(),
            r#"{"round":2,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string(),
        ];
        let text = render(&analyze(&lines));
        assert!(text.contains("(100ms)"), "{}", text);
        assert!(!text.contains("(0ms)"), "{}", text);
        assert!(text.contains("(not measured)"), "{}", text);
    }

    #[test]
    fn render_avg_with_no_timing_is_not_measured() {
        let lines = vec![r#"{"round":1,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string()];
        let text = render(&analyze(&lines));
        assert!(text.contains("avg=not measured"), "{}", text);
        assert!(!text.contains("avg=0ms"), "{}", text);
    }

    #[test]
    fn parsed_zero_confidence_is_unmeasured() {
        let review = parse_ai_analysis("VERDICT|revise|thin answer\nCONFIDENCE|0");
        assert_eq!(review.confidence, None);
        let real = parse_ai_analysis("VERDICT|accept|ok\nCONFIDENCE|80");
        assert_eq!(real.confidence, Some(80));
    }

    #[test]
    fn zero_confidence_is_not_a_reported_measurement() {
        let zero = vec![r#"{"round":1,"kind":"ai_analysis","payload":{"model":"m","confidence":0}}"#.to_string()];
        let real = vec![r#"{"round":1,"kind":"ai_analysis","payload":{"model":"m","confidence":80}}"#.to_string()];
        assert_eq!(analyze(&zero).ai[0].review.confidence, None);
        assert_eq!(analyze(&real).ai[0].review.confidence, Some(80));
    }

    #[test]
    fn self_test_without_passed_field_is_unknown() {
        let lines = vec![
            r#"{"round":1,"kind":"autopilot_test","payload":{}}"#.to_string(),
            r#"{"round":1,"kind":"autopilot_test","payload":{"passed":"true"}}"#.to_string(),
            r#"{"round":1,"kind":"autopilot_test","payload":{"passed":"false"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.self_tests[0].passed, None);
        assert_eq!(analysis.self_tests[1].passed, Some(true));
        assert_eq!(analysis.self_tests[2].passed, Some(false));
    }

    #[test]
    fn self_test_without_verification_field_is_unknown() {
        let lines = vec![r#"{"round":1,"kind":"autopilot_test","payload":{"passed":"true"}}"#.to_string()];
        let analysis = analyze(&lines);
        assert_eq!(analysis.self_tests.len(), 1);
        assert_eq!(analysis.self_tests[0].capability_verified, None);
    }

    #[test]
    fn self_test_records_capability_verification_field() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"autopilot_test\",\"payload\":{\"passed\":\"true\",\"capability_verified\":\"false\"}}".to_string(),
            "{\"round\":1,\"kind\":\"autopilot_test\",\"payload\":{\"passed\":\"true\",\"capability_verified\":\"true\"}}".to_string(),
        ];
        let analysis = analyze(&lines);
        assert_eq!(analysis.self_tests.len(), 2);
        assert_eq!(analysis.self_tests[0].capability_verified, Some(false));
        assert_eq!(analysis.self_tests[1].capability_verified, Some(true));
    }

    #[test]
    fn recovery_event_after_completion_does_not_reclassify_model_done() {
        let lines = vec![
            r#"{"kind":"task_completed","payload":{"conversation":"c1"}}"#.to_string(),
            r#"{"kind":"stall_recovery","payload":{"conversation":"c1"}}"#.to_string(),
            r#"{"kind":"task_completed","payload":{"conversation":"c1"}}"#.to_string(),
        ];
        assert_eq!(completion_source_counts(&lines), (1, 1, 0, 0));
    }

    #[test]
    fn unlabeled_completion_uses_logged_recovery_event() {
        let lines = vec![
            "{\"kind\":\"stall_recovery\",\"payload\":{\"conversation\":\"c1\"}}".to_string(),
            "{\"kind\":\"task_completed\",\"payload\":{\"conversation\":\"c1\"}}".to_string(),
        ];
        assert_eq!(completion_source_counts(&lines), (0, 1, 0, 0));
        let explicit = vec![
            "{\"kind\":\"stall_recovery\",\"payload\":{\"conversation\":\"c1\"}}".to_string(),
            "{\"kind\":\"task_completed\",\"payload\":{\"conversation\":\"c1\",\"completion_source\":\"model_done\"}}".to_string(),
        ];
        assert_eq!(completion_source_counts(&explicit), (1, 0, 0, 0));
    }

    #[test]
    fn completion_metrics_counts_false_completions_as_placeholder_failures() {
        let lines = vec![
            "{\"kind\":\"task_step\"}".to_string(),
            "{\"kind\":\"task_step\"}".to_string(),
            "{\"kind\":\"false_completion\"}".to_string(),
            "{\"kind\":\"placeholder_completion\"}".to_string(),
        ];
        assert_eq!(completion_metrics(&lines), (0, 2, 0));
        let findings = analyze(&lines).findings;
        assert!(
            findings.iter().any(|f| f.contains("placeholder DONE 2 (100%)")),
            "{:?}",
            findings
        );
    }

    #[test]
    fn completion_metrics_count_recovery_events() {
        let lines = vec![
            "{\"kind\":\"task_step\"}".to_string(),
            "{\"kind\":\"placeholder_completion\"}".to_string(),
            "{\"kind\":\"task_answer_repair\"}".to_string(),
            "{\"kind\":\"task_completed\"}".to_string(),
            "{\"kind\":\"task_incomplete\"}".to_string(),
        ];
        assert_eq!(completion_metrics(&lines), (1, 1, 1));
        assert_eq!(completion_metrics(&[]), (0, 0, 0));
    }

    #[test]
    fn missing_judge_blocks_is_counted() {
        assert_eq!(missing_judge_blocks(4, 4), 0);
        assert_eq!(missing_judge_blocks(5, 2), 3);
        assert_eq!(missing_judge_blocks(2, 5), 0);
        assert_eq!(missing_judge_blocks(3, 0), 3);
    }

    #[test]
    fn fresh_cycle_line_ignores_stale_sessions() {
        let stale = "{\"seq\":10,\"kind\":\"model_call\",\"payload\":{\"tag\":\"cycle1\",\"prompt_tokens\":75000}}".to_string();
        let fresh = "{\"seq\":20,\"kind\":\"model_call\",\"payload\":{\"tag\":\"cycle1-s42\",\"prompt_tokens\":100}}".to_string();
        let other = "{\"seq\":30,\"kind\":\"model_call\",\"payload\":{\"tag\":\"cycle2-s42\",\"prompt_tokens\":50}}".to_string();
        assert!(!fresh_cycle_line(&stale, "cycle1-s42"));
        assert!(fresh_cycle_line(&fresh, "cycle1-s42"));
        assert!(!fresh_cycle_line(&other, "cycle1-s42"));
        assert!(cycle_in_session(&fresh, "s42"));
        assert!(cycle_in_session(&other, "s42"));
        assert!(!cycle_in_session(&stale, "s42"));
    }

    #[test]
    fn repeated_wave_detects_identical_review_and_capability() {
        let previous_added = vec!["formatter".to_string()];
        assert!(repeated_wave(
            "revise",
            "same reason",
            &previous_added,
            "revise",
            "same reason",
            &previous_added
        ));
        assert!(!repeated_wave(
            "revise",
            "same reason",
            &previous_added,
            "accept",
            "same reason",
            &previous_added
        ));
        assert!(!repeated_wave(
            "revise",
            "same reason",
            &previous_added,
            "revise",
            "new reason",
            &previous_added
        ));
        assert!(!repeated_wave(
            "revise",
            "same reason",
            &previous_added,
            "revise",
            "same reason",
            &vec!["comparison".to_string()]
        ));
    }

    #[test]
    fn repeated_capability_review_is_stagnation() {
        let lines: Vec<String> = (1..=3)
            .map(|round| {
                line(
                    round,
                    "autopilot_cycle",
                    "autopilot",
                    vec![
                        ("verdict".into(), Value::Str("revise".into())),
                        (
                            "reason".into(),
                            Value::Str("capability exists but response is unstructured".into()),
                        ),
                        ("added".into(), Value::List(vec!["formatter".into()])),
                    ],
                )
            })
            .collect();
        let findings = analyze(&lines).findings;
        assert!(
            findings.iter().any(|f| f.contains("autopilot stagnant")),
            "findings: {:?}",
            findings
        );
    }

    #[test]
    fn a_new_capability_breaks_stagnation() {
        let mut lines: Vec<String> = Vec::new();
        for (round, added) in [(1, "formatter"), (2, "formatter"), (3, "comparison")] {
            lines.push(line(
                round,
                "autopilot_cycle",
                "autopilot",
                vec![
                    ("verdict".into(), Value::Str("revise".into())),
                    ("reason".into(), Value::Str("same reason".into())),
                    ("added".into(), Value::List(vec![added.into()])),
                ],
            ));
        }
        let findings = analyze(&lines).findings;
        assert!(
            !findings.iter().any(|f| f.contains("autopilot stagnant")),
            "findings: {:?}",
            findings
        );
    }

    #[test]
    fn analyzes_two_models_and_detects_shared_functions() {
        let lines = vec![
            line(1, "round_start", "a", vec![("available_before".into(), Value::List(vec![]))]),
            line(1, "needs_declared", "a", vec![("names".into(), Value::List(vec!["add".into()]))]),
            line(1, "functions_added", "a", vec![("added".into(), Value::List(vec!["add".into()]))]),
            line(1, "round_end", "a", vec![("total_ms".into(), Value::Num(12))]),
            line(2, "round_start", "b", vec![("available_before".into(), Value::List(vec![]))]),
            line(2, "needs_declared", "b", vec![("names".into(), Value::List(vec!["add".into(), "shout".into()]))]),
            line(2, "functions_added", "b", vec![("added".into(), Value::List(vec!["shout".into()]))]),
            line(2, "round_end", "b", vec![("total_ms".into(), Value::Num(9))]),
        ];
        let a = analyze(&lines);
        assert_eq!(a.rounds.len(), 2);
        assert_eq!(a.models.len(), 2);
        assert!(a.shared.contains("add"));
        assert!(a.unique["b"].contains("shout"));
        assert!(render(&a).contains("Shared across models (1): add"));
    }

    #[test]
    fn incomplete_cycle_does_not_reuse_the_previous_review() {
        let lines = vec![
            r#"{"round":1,"kind":"ai_analysis","payload":{"prompt_text":"tag=cycle1-a","verdict":"revise"}}"#.to_string(),
            r#"{"round":2,"kind":"task_incomplete","payload":{}}"#.to_string(),
        ];
        assert!(review_for_tag(&lines, "cycle2-b").is_none());
        assert!(review_for_tag(&lines, "cycle1-a").is_some());
    }

    #[test]
    fn long_task_rounds_are_not_accused_of_ignoring_the_need_protocol() {
        let lines = vec![
            r#"{"round":640,"kind":"task_step","model":"qwen","payload":{"task_id":"sum-pair","raw":"DONE|The sum of 2 and 3 is 5."}}"#.to_string(),
            r#"{"round":640,"kind":"task_completed","model":"qwen","payload":{"task_id":"sum-pair","success":"true"}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert!(
            !analysis.findings.iter().any(|f| f.contains("ignored the NEED protocol")),
            "{:?}",
            analysis.findings
        );
        let draft = draft_review(&lines);
        assert!(
            !draft.iter().any(|item| item.starts_with("DEFECT|answer echoed or ignored protocol")),
            "{:?}",
            draft
        );
    }

    #[test]
    fn protocol_round_without_declarations_still_reports_the_gap() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":10}}"#.to_string(),
        ];
        let analysis = analyze(&lines);
        assert!(
            analysis.findings.iter().any(|f| f.contains("ignored the NEED protocol")),
            "{:?}",
            analysis.findings
        );
        let draft = draft_review(&lines);
        assert!(
            draft.iter().any(|item| item.starts_with("DEFECT|answer echoed or ignored protocol")),
            "{:?}",
            draft
        );
    }
}
