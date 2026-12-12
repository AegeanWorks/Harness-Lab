//! PURE benchmark analysis. All inputs are log lines; no I/O, no clock.
//!
//! Mirrors the `anvil` project's approach: a robust median, explicit arms,
//! and a verdict that compares capability gained first and speed second.

use std::collections::{BTreeMap, BTreeSet};

use crate::analyze::{analyze, Analysis, RoundAnalysis};
use crate::core::revision_is_committed;
use crate::events::{escape, extract_str};

/// Linear-interpolated quantile over sorted values (0..=1).
pub fn quantile(sorted: &[u128], q: f64) -> Option<u128> {
    if sorted.is_empty() {
        return None;
    }
    let q = q.clamp(0.0, 1.0);
    let position = (sorted.len() - 1) as f64 * q;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    if lower == upper {
        return Some(sorted[lower]);
    }
    let fraction = position - lower as f64;
    let value = sorted[lower] as f64 * (1.0 - fraction) + sorted[upper] as f64 * fraction;
    Some(value.round() as u128)
}

/// Interquartile range; `None` until there are at least two samples.
pub fn iqr(values: &[u128]) -> Option<u128> {
    if values.len() < 2 {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    Some(quantile(&sorted, 0.75)? - quantile(&sorted, 0.25)?)
}

/// Robust central value — a single slow run must not dominate.
pub fn median(values: &[u128]) -> u128 {
    if values.is_empty() {
        return 0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[middle]
    } else {
        (sorted[middle - 1] + sorted[middle]) / 2
    }
}

/// One docked model's measured performance.
#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub model: String,
    pub tag: String,
    pub conversation: String,
    pub rev: String,
    pub tasks: Vec<String>,
    pub rounds: usize,
    pub functions_added: usize,
    pub functions_added_recorded: bool,
    /// Inventory at the end of the leg, used for fair before/after deltas.
    pub functions_final: usize,
    pub functions_final_recorded: bool,
    pub total_ms: u128,
    pub mean_ms: u128,
    pub median_ms: u128,
    pub min_ms: u128,
    pub max_ms: u128,
    /// Per-round recorded durations, the basis for spread and IQR.
    pub durations: Vec<u128>,
    pub avg_probe_ms: u128,
    pub probe_ms_recorded: bool,
    pub avg_evolve_ms: u128,
    pub evolve_ms_recorded: bool,
    pub avg_answer_ms: u128,
    pub answer_ms_recorded: bool,
    pub prompt_tokens: u128,
    pub tokens_recorded: bool,
    pub completion_tokens: u128,
    pub avg_call_ms: u128,
    pub call_ms_recorded: bool,
    pub success_rate: f64,
    pub tool_call_success_rate: f64,
    pub echo_rate: f64,
    pub answer_rate: f64,
    pub context_pct: u128,
    pub context_pct_recorded: bool,
    pub adherence_rate: f64,
    pub incomplete_rate: f64,
    pub cap_rate: f64,
    pub success_samples: usize,
    pub tool_call_samples: usize,
    pub echo_samples: usize,
    pub timing_samples: usize,
    pub answer_samples: usize,
    pub adherence_samples: usize,
    pub cap_samples: usize,
}

/// Demo/fixture profiles used by hermetic tests. They can appear in the
/// docked-model table, but they must never back a headline before/after claim.
pub fn is_fixture_model(model: &str) -> bool {
    matches!(model, "alpha" | "beta" | "self" | "strict-need-fixture")
}

/// One duration per repeat trial: steps that share a trial are summed, so
/// variance reflects trial-to-trial spread rather than intra-trial steps.
fn trial_durations(rounds: &[RoundAnalysis]) -> Vec<u128> {
    let mut by_trial: BTreeMap<String, u128> = BTreeMap::new();
    let mut ungrouped: Vec<u128> = Vec::new();
    for round in rounds.iter().filter(|round| round.total_ms_recorded) {
        if round.trial.is_empty() {
            ungrouped.push(round.total_ms);
        } else {
            *by_trial.entry(round.trial.clone()).or_insert(0) += round.total_ms;
        }
    }
    let mut durations: Vec<u128> = by_trial.into_values().collect();
    // Once an arm has trial ids, only trial sums count; earlier untagged
    // rounds from before the trial id existed must not inflate the sample.
    if durations.is_empty() {
        durations.extend(ungrouped);
    }
    durations
}

impl Arm {
    pub fn from_rounds(model: &str, rounds: &[RoundAnalysis]) -> Self {
        let count = rounds.len();
        let times: Vec<u128> = rounds.iter().map(|r| r.total_ms).collect();
        let measured: Vec<u128> = rounds
            .iter()
            .filter(|round| round.total_ms_recorded)
            .map(|round| round.total_ms)
            .collect();
        let success_samples = rounds.iter().filter(|round| round.success.is_some()).count();
        let tool_call_samples = rounds.iter().filter(|round| round.tool_call_success.is_some()).count();
        let echo_samples = rounds.iter().filter(|round| round.echo_detected.is_some()).count();
        let durations = trial_durations(rounds);
        let timing_samples = durations.len();
        let probe_ms_recorded = rounds.iter().any(|round| round.probe_ms_recorded);
        let evolve_ms_recorded = rounds.iter().any(|round| round.evolve_ms_recorded);
        let answer_ms_recorded = rounds.iter().any(|round| round.answer_ms_recorded);
        let call_ms_recorded = rounds.iter().any(|round| round.model_call_ms_recorded);
        let answer_samples = rounds.iter().filter(|round| round.answer_recorded).count();
        let adherence_samples = rounds.iter().filter(|round| round.probe_recorded).count();
        let total_ms: u128 = times.iter().sum();
        let sum = |pick: fn(&RoundAnalysis) -> u128, recorded: fn(&RoundAnalysis) -> bool| -> u128 {
            let measured: Vec<u128> = rounds.iter().filter(|round| recorded(round)).map(pick).collect();
            measured.iter().sum::<u128>() / measured.len().max(1) as u128
        };
        let mut tasks: Vec<String> = rounds.iter().map(|r| r.task_id.clone()).collect();
        tasks.sort();
        tasks.dedup();
        Self {
            model: model.to_string(),
            tag: rounds.first().map(|r| r.tag.clone()).unwrap_or_default(),
            conversation: rounds.first().map(|r| r.conversation.clone()).unwrap_or_default(),
            rev: rounds.first().map(|r| r.harness_rev.clone()).unwrap_or_default(),
            tasks,
            rounds: count,
            functions_added: rounds.iter().map(|r| r.added.len()).sum(),
            functions_added_recorded: rounds.iter().all(|round| round.added_recorded),
            functions_final: rounds
                .iter()
                .rev()
                .find(|round| round.after_count_recorded)
                .map(|round| round.after_count as usize)
                .unwrap_or(0),
            functions_final_recorded: rounds
                .iter()
                .any(|round| round.after_count_recorded),
            total_ms,
            mean_ms: measured.iter().sum::<u128>() / measured.len().max(1) as u128,
            median_ms: median(&durations),
            min_ms: durations.iter().copied().min().unwrap_or(0),
            max_ms: durations.iter().copied().max().unwrap_or(0),
            durations: durations.clone(),
            avg_probe_ms: sum(|r| r.probe_ms, |r| r.probe_ms_recorded),
            avg_evolve_ms: sum(|r| r.evolve_ms, |r| r.evolve_ms_recorded),
            avg_answer_ms: sum(|r| r.answer_ms, |r| r.answer_ms_recorded),
            prompt_tokens: rounds.iter().map(|r| r.prompt_tokens).sum(),
            tokens_recorded: !rounds.is_empty()
                && rounds.iter().all(|round| round.tokens_recorded),
            completion_tokens: rounds.iter().map(|r| r.completion_tokens).sum(),
            avg_call_ms: sum(|r| r.model_call_ms, |r| r.model_call_ms_recorded),
            success_rate: {
                let measured: Vec<&crate::analyze::RoundAnalysis> = rounds
                    .iter()
                    .filter(|round| round.success.is_some())
                    .collect();
                measured
                    .iter()
                    .filter(|round| round.success == Some(true))
                    .count() as f64
                    / measured.len().max(1) as f64
            },
            tool_call_success_rate: {
                let recorded = rounds.iter().filter(|round| round.tool_call_success.is_some()).count();
                rounds
                    .iter()
                    .filter(|round| round.tool_call_success == Some(true))
                    .count() as f64
                    / recorded.max(1) as f64
            },
            echo_rate: {
                let recorded = rounds.iter().filter(|round| round.echo_detected.is_some()).count();
                rounds
                    .iter()
                    .filter(|round| round.echo_detected == Some(true))
                    .count() as f64
                    / recorded.max(1) as f64
            },
            answer_rate: {
                let recorded = rounds.iter().filter(|round| round.answer_recorded).count();
                rounds
                    .iter()
                    .filter(|round| round.answer_recorded && crate::answer::has_result(&round.final_answer))
                    .count() as f64
                    / recorded.max(1) as f64
            },
            context_pct: rounds.iter().map(|r| r.context_pct).max().unwrap_or(0),
            context_pct_recorded: rounds.iter().any(|round| round.context_pct_recorded),
            adherence_rate: crate::needs::adherence(
                &rounds
                    .iter()
                    .filter(|round| round.probe_recorded)
                    .map(|round| round.raw_probe.clone())
                    .collect::<Vec<_>>(),
            ),
            incomplete_rate: 0.0,
            cap_rate: 0.0,
            success_samples,
            tool_call_samples,
            echo_samples,
            timing_samples,
            probe_ms_recorded,
            evolve_ms_recorded,
            answer_ms_recorded,
            call_ms_recorded,
            answer_samples,
            adherence_samples,
            cap_samples: 0,
        }
    }

    /// Stable machine-readable form for `benchmark.json`.
    pub fn to_json(&self) -> String {
        format!(
            "{{\"model\":\"{}\",\"leg_kind\":\"{}\",\"tag\":\"{}\",\"conversation\":\"{}\",\"rev\":\"{}\",\"tasks\":[{}],\"rounds\":{},\"functions_added\":{},\"functions_added_recorded\":{},\"functions_final\":{},\"functions_final_recorded\":{},\"total_ms\":{},\"mean_ms\":{},\"median_ms\":{},\"min_ms\":{},\"max_ms\":{},\"avg_probe_ms\":{},\"avg_evolve_ms\":{},\"avg_answer_ms\":{},\"prompt_tokens\":{},\"completion_tokens\":{},\"avg_call_ms\":{},\"success_rate\":{},\"tool_call_success_rate\":{},\"echo_rate\":{},\"answer_rate\":{},\"context_pct\":{},\"context_pct_recorded\":{},\"adherence_rate\":{},\"incomplete_rate\":{},\"cap_rate\":{},\"success_samples\":{},\"echo_samples\":{},\"tool_call_samples\":{},\"timing_samples\":{},\"answer_samples\":{},\"adherence_samples\":{},\"cap_samples\":{}}}",
            escape(&self.model),
            if is_fixture_model(&self.model) { "fixture" } else { "real" },
            escape(&self.tag),
            escape(&self.conversation),
            escape(&self.rev),
            self.tasks.iter().map(|t| format!("\"{}\"", escape(t))).collect::<Vec<_>>().join(","),
            self.rounds,
            json_num(self.functions_added as u128, self.functions_added_recorded),
            self.functions_added_recorded,
            json_num(self.functions_final as u128, self.functions_final_recorded),
            self.functions_final_recorded,
            json_num(self.total_ms, self.timing_samples > 0),
            json_num(self.mean_ms, self.timing_samples > 0),
            json_num(self.median_ms, self.timing_samples > 0),
            json_num(self.min_ms, self.timing_samples > 0),
            json_num(self.max_ms, self.timing_samples > 0),
            json_num(self.avg_probe_ms, self.probe_ms_recorded),
            json_num(self.avg_evolve_ms, self.evolve_ms_recorded),
            json_num(self.avg_answer_ms, self.answer_ms_recorded),
            json_num(self.prompt_tokens, self.tokens_recorded),
            json_num(self.completion_tokens, self.tokens_recorded),
            json_num(self.avg_call_ms, self.call_ms_recorded),
            json_rate(self.success_rate, self.success_samples),
            json_rate(self.tool_call_success_rate, self.tool_call_samples),
            json_rate(self.echo_rate, self.echo_samples),
            json_rate(self.answer_rate, self.answer_samples),
            json_num(self.context_pct, self.context_pct_recorded),
            self.context_pct_recorded,
            json_rate(self.adherence_rate, self.adherence_samples),
            json_rate(self.incomplete_rate, self.cap_samples),
            json_rate(self.cap_rate, self.cap_samples),
            self.success_samples,
            self.echo_samples,
            self.tool_call_samples,
            self.timing_samples,
            self.answer_samples,
            self.adherence_samples,
            self.cap_samples
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Adopt,
    Reject,
    Tradeoff,
    Incomparable,
    /// Same harness revision: the timer difference is caching/warmup.
    NoChange,
    /// Revision is not a clean commit, so it cannot back a claim.
    Uncommitted,
    /// Too few rounds in one leg to distinguish signal from variance.
    InsufficientData,
    /// A leg's timing spread is too large to compare reliably.
    Unstable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    pub function_delta: i64,
    pub function_delta_recorded: bool,
    pub success_delta_recorded: bool,
    /// Median milliseconds of the baseline arm.
    pub before_ms: u128,
    /// Median milliseconds of the post-change arm.
    pub after_ms: u128,
    pub speed_ratio: f64,
    pub same_tasks: bool,
    /// Before and after must never share a conversation (G-014).
    pub same_conversation: bool,
    pub same_rev: bool,
    pub revision_committed: bool,
    /// What reverting to `before` would do to capability and speed.
    pub revert_function_delta: i64,
    pub revert_speed_ratio: f64,
    pub success_delta: f64,
    pub echo_delta: f64,
    pub tool_call_delta: f64,
    pub answer_delta: f64,
    pub adherence_delta: f64,
    pub cap_rate_delta: f64,
    pub verdict: Verdict,
    pub reason: String,
}

/// Capability first: more functions gained wins even if slower. A slower arm
/// with the same capability is a tradeoff that must be reported, not hidden.
/// Finite speed ratio: a missing/zero duration is never an infinite speedup.
fn json_rate(rate: f64, samples: usize) -> String {
    if samples == 0 {
        "null".to_string()
    } else {
        rate.to_string()
    }
}

fn signed_rate_cell(value: f64, measured: bool) -> String {
    if measured {
        format!("{:+}", value)
    } else {
        "not measured".to_string()
    }
}

fn signed_cell(value: i64, measured: bool) -> String {
    if measured {
        value.to_string()
    } else {
        "not measured".to_string()
    }
}

fn json_delta(delta: f64, measured: bool) -> String {
    if measured {
        delta.to_string()
    } else {
        "null".to_string()
    }
}

fn json_signed(value: i64, measured: bool) -> String {
    if measured {
        value.to_string()
    } else {
        "null".to_string()
    }
}

fn json_num(value: u128, measured: bool) -> String {
    if measured {
        value.to_string()
    } else {
        "null".to_string()
    }
}

fn recorded_cell(value: u128, recorded: bool) -> String {
    if recorded {
        value.to_string()
    } else {
        "not measured".to_string()
    }
}

fn phase_cell(probe: u128, evolve: u128, answer: u128, pr: bool, er: bool, ar: bool) -> String {
    let cell = |value: u128, recorded: bool| if recorded { value.to_string() } else { "not measured".to_string() };
    format!("{}/{}/{} ms", cell(probe, pr), cell(evolve, er), cell(answer, ar))
}

fn rate_cell(rate: f64, samples: usize) -> String {
    if samples == 0 {
        "not measured".to_string()
    } else {
        let credit = rate * samples as f64;
        let pct = rate * 100.0;
        let pct_text = if (pct - pct.round()).abs() < 1e-9 {
            format!("{:.0}", pct)
        } else {
            format!("{:.1}", pct)
        };
        // Partial protocol credit (e.g. 0.5 for a truncated declaration)
        // must stay visible; rounding it to a full hit would forge evidence.
        if (credit - credit.round()).abs() < 1e-9 {
            format!("{}% ({}/{})", pct_text, credit.round() as usize, samples)
        } else {
            format!("{}% ({:.1}/{})", pct_text, credit, samples)
        }
    }
}

fn speed_endpoint(ms: u128) -> String {
    if ms == 0 {
        "not measured".to_string()
    } else {
        format!("{}ms", ms)
    }
}

fn timing_cell(value: u128, timed: usize, total: usize) -> String {
    if timed == 0 {
        "not measured".to_string()
    } else {
        format!("{} ({}/{})", value, timed, total)
    }
}

pub fn timing_is_measured(before_ms: u128, after_ms: u128) -> bool {
    before_ms > 0 && after_ms > 0
}

fn speed_json(before_ms: u128, after_ms: u128, ratio: f64) -> String {
    if timing_is_measured(before_ms, after_ms) {
        ratio.to_string()
    } else {
        "null".to_string()
    }
}

fn speed_label(before_ms: u128, after_ms: u128) -> String {
    if timing_is_measured(before_ms, after_ms) {
        format!("x{:.2}", finite_ratio(before_ms, after_ms))
    } else {
        "speed not measured".to_string()
    }
}

fn finite_ratio(numerator: u128, denominator: u128) -> f64 {
    if denominator == 0 {
        if numerator == 0 { 1.0 } else { 0.0 }
    } else {
        numerator as f64 / denominator as f64
    }
}

pub fn compare_arms(before: &Arm, after: &Arm) -> Comparison {
    let function_delta = after.functions_final as i64 - before.functions_final as i64;
    let speed_ratio = finite_ratio(before.median_ms, after.median_ms);
    let tasks_recorded = !before.tasks.is_empty()
        && before.tasks.iter().chain(after.tasks.iter()).all(|task| !task.is_empty());
    let same_tasks = tasks_recorded && before.tasks == after.tasks;
    let same_conversation = !before.conversation.is_empty()
        && before.conversation == after.conversation;
    let same_rev = before.rev == after.rev;
    let revision_committed =
        revision_is_committed(&before.rev) && revision_is_committed(&after.rev);
    let success_delta = after.success_rate - before.success_rate;
    let echo_delta = after.echo_rate - before.echo_rate;
    let tool_call_delta = after.tool_call_success_rate - before.tool_call_success_rate;
    let answer_delta = after.answer_rate - before.answer_rate;
    let adherence_delta = after.adherence_rate - before.adherence_rate;
    // A leg with no long-task events contributes no cap-rate evidence.
    let cap_rate_delta = if before.cap_samples > 0 && after.cap_samples > 0 {
        after.cap_rate - before.cap_rate
    } else {
        0.0
    };
    let verdict = if !same_tasks {
        // A capability delta measured on different tasks says nothing about
        // the models; an honest article must not present it as a verdict.
        Verdict::Incomparable
    } else if same_conversation {
        // Mixed-phase conversations contaminate the comparison (G-014).
        Verdict::Incomparable
    } else if before.rounds < 2 || after.rounds < 2 {
        Verdict::InsufficientData
    } else if !(before.success_samples > 0
        && after.success_samples > 0
        && before.echo_samples > 0
        && after.echo_samples > 0
        && before.tool_call_samples > 0
        && after.tool_call_samples > 0
        && before.answer_samples > 0
        && after.answer_samples > 0
        && before.adherence_samples > 0
        && after.adherence_samples > 0)
    {
        // Unmeasured rates are not measured failures; no quality delta may be claimed.
        Verdict::InsufficientData
    } else if !before.functions_final_recorded || !after.functions_final_recorded {
        Verdict::InsufficientData
    } else if !revision_committed {
        Verdict::Uncommitted
    } else if before.median_ms == 0 || after.median_ms == 0 {
        // Two zero medians mean no timing was logged, not a real speed tie.
        Verdict::InsufficientData
    } else if same_rev {
        // Same source and same commit: the speed difference is caching, not a
        // harness improvement (G-021).
        Verdict::NoChange
    } else if success_delta < -0.01
        || echo_delta > 0.01
        || tool_call_delta < -0.01
        || answer_delta < -0.01
        || adherence_delta < -0.01
        || cap_rate_delta > 0.01
        || function_delta < 0
    {
        // A drop in correctness or a rise in echoed answers outranks any
        // speed or capability gain: the harness got worse at its job (G-022).
        Verdict::Reject
    } else if success_delta > 0.01 {
        // A higher task-success rate is a correctness gain, not a timer
        // artefact; it outranks timing variance like the other quality signals.
        Verdict::Adopt
    } else if adherence_delta > 0.01 {
        // A protocol adherence gain is not a timer artefact either.
        Verdict::Adopt
    } else if answer_delta > 0.01 {
        // More extracted results is a correctness gain, not a timer artefact,
        // so it outranks timing variance (the only signal it can affect).
        Verdict::Adopt
    } else if tool_call_delta > 0.01 {
        // Fewer failed tool calls is a quality gain, not a timer artefact.
        Verdict::Adopt
    } else if echo_delta < -0.01 {
        // Less echoed output is a quality gain, not a timer artefact.
        Verdict::Adopt
    } else if cap_rate_delta < -0.01 {
        // Fewer long tasks hit the cap: a real quality gain, not a timer artefact.
        Verdict::Adopt
    } else if before.max_ms > before.min_ms.saturating_mul(3)
        || after.max_ms > after.min_ms.saturating_mul(3)
    {
        Verdict::Unstable
    } else if function_delta > 0 {
        Verdict::Adopt
    } else if speed_ratio > 1.0 {
        // A committed internal speed change with no capability delta is real.
        Verdict::Adopt
    } else {
        Verdict::Tradeoff
    };
    let revert_speed_ratio = finite_ratio(after.median_ms, before.median_ms);
    let speed_tied = before.median_ms == after.median_ms;
    let quality_changed = success_delta.abs() > 0.01
        || echo_delta.abs() > 0.01
        || tool_call_delta.abs() > 0.01
        || answer_delta.abs() > 0.01
        || adherence_delta.abs() > 0.01
        || cap_rate_delta.abs() > 0.01
        || function_delta != 0;
    let reason = match verdict {
        Verdict::Incomparable => {
            if !tasks_recorded {
                "task set not recorded in a leg".to_string()
            } else if !same_tasks {
                "different task sets".to_string()
            } else {
                "before and after share a conversation".to_string()
            }
        }
        Verdict::InsufficientData => {
            if before.success_samples == 0
                || after.success_samples == 0
                || before.echo_samples == 0
                || after.echo_samples == 0
                || before.tool_call_samples == 0
                || after.tool_call_samples == 0
                || before.answer_samples == 0
                || after.answer_samples == 0
                || before.adherence_samples == 0
                || after.adherence_samples == 0
            {
                "quality metric not measured in a leg".to_string()
            } else if !before.functions_final_recorded || !after.functions_final_recorded {
                "final inventory not measured in a leg".to_string()
            } else if before.median_ms == 0 || after.median_ms == 0 {
                "no timing data in a leg".to_string()
            } else {
                "fewer than two rounds in a leg".to_string()
            }
        }
        Verdict::Unstable => "timing spread above 3x".to_string(),
        Verdict::Uncommitted => "revision is not a clean git commit".to_string(),
        Verdict::NoChange => if quality_changed {
            "same harness revision; quality difference not attributable to the harness"
                .to_string()
        } else {
            "same harness revision; speed difference is caching".to_string()
        },
        Verdict::Reject => {
            if success_delta < -0.01 {
                "success rate dropped".to_string()
            } else if echo_delta > 0.01 {
                "echo rate rose".to_string()
            } else if tool_call_delta < -0.01 {
                "tool calls regressed".to_string()
            } else if answer_delta < -0.01 {
                "answer correctness dropped".to_string()
            } else if adherence_delta < -0.01 {
                "protocol adherence dropped".to_string()
            } else if cap_rate_delta > 0.01 {
                "long-task cap hit rate rose".to_string()
            } else {
                "capability lost".to_string()
            }
        }
        Verdict::Adopt => {
            // Credit the signal that actually earned the verdict, in the same
            // order as the verdict chain (quality before capability/speed).
            if success_delta > 0.01 {
                "success improved".to_string()
            } else if adherence_delta > 0.01 {
                "protocol adherence improved".to_string()
            } else if answer_delta > 0.01 {
                "answer correctness improved".to_string()
            } else if tool_call_delta > 0.01 {
                "tool calls improved".to_string()
            } else if echo_delta < -0.01 {
                "echo rate fell".to_string()
            } else if cap_rate_delta < -0.01 {
                "long-task cap hit rate fell".to_string()
            } else if function_delta > 0 {
                "capability gained".to_string()
            } else {
                "committed internal speed gain".to_string()
            }
        }
        Verdict::Tradeoff => {
            if speed_tied {
                "equal capability, quality and speed".to_string()
            } else {
                "equal capability and quality, slower leg".to_string()
            }
        }
    };
    Comparison {
        function_delta,
        function_delta_recorded: before.functions_final_recorded && after.functions_final_recorded,
        success_delta_recorded: before.success_samples > 0 && after.success_samples > 0,
        before_ms: before.median_ms,
        after_ms: after.median_ms,
        speed_ratio,
        same_tasks,
        same_rev,
        revision_committed,
        revert_function_delta: -function_delta,
        revert_speed_ratio,
        same_conversation,
        success_delta,
        echo_delta,
        tool_call_delta,
        answer_delta,
        adherence_delta,
        cap_rate_delta,
        verdict,
        reason,
    }
}

/// All measured arms plus the adjacent-round comparison, derived from the log.
#[derive(Debug)]
pub struct BenchmarkReport {
    pub arms: Vec<Arm>,
    pub analysis: Analysis,
}

pub fn summarize(lines: &[String]) -> BenchmarkReport {
    let analysis = analyze(lines);
    let mut grouped: BTreeMap<(String, String), Vec<RoundAnalysis>> = BTreeMap::new();
    for round in &analysis.rounds {
        grouped
            .entry((round.tag.clone(), round.model.clone()))
            .or_default()
            .push(round.clone());
    }
    let mut conversations: BTreeMap<(String, String), BTreeSet<String>> =
        BTreeMap::new();
    for round in &analysis.rounds {
        conversations
            .entry((round.tag.clone(), round.model.clone()))
            .or_default()
            .insert(round.conversation.clone());
    }
    let mut arms: Vec<Arm> = grouped
        .iter()
        .map(|((_, model), rounds)| Arm::from_rounds(model, rounds))
        .collect();
    // Arm::from_rounds only sees measured rounds; cap hits are separate
    // events, so count them from the log and publish the real rate.
    for arm in &mut arms {
        let arm_conversations = conversations
            .get(&(arm.tag.clone(), arm.model.clone()))
            .cloned()
            .unwrap_or_default();
        let in_arm = |line: &&String| {
            extract_str(line, "conversation")
                .map(|conversation| arm_conversations.contains(&conversation))
                .unwrap_or(false)
        };
        let completed = lines
            .iter()
            .filter(|line| line.contains("\"kind\":\"task_completed\""))
            .filter(in_arm)
            .count();
        let incomplete = lines
            .iter()
            .filter(|line| line.contains("\"kind\":\"task_incomplete\""))
            .filter(in_arm)
            .count();
        let total = completed + incomplete;
        arm.cap_samples = total;
        if total > 0 {
            let rate = incomplete as f64 / total as f64;
            arm.incomplete_rate = rate;
            arm.cap_rate = rate;
        }
    }
    BenchmarkReport { arms, analysis }
}

impl BenchmarkReport {
    /// Only a `before` arm and an `after` arm for the SAME model and the SAME
    /// task set can justify a change claim (project guideline G-013).
    pub fn before_after(&self) -> Vec<(&Arm, &Arm, Comparison)> {
        let mut pairs = Vec::new();
        for before in self.arms.iter().filter(|arm| arm.tag == "before") {
            let befores = self
                .arms
                .iter()
                .filter(|arm| arm.tag == "before" && arm.model == before.model)
                .count();
            let afters: Vec<&Arm> = self
                .arms
                .iter()
                .filter(|arm| arm.tag == "after" && arm.model == before.model)
                .collect();
            // Two legs for one phase make the pair ambiguous; picking one
            // silently would publish a claim nobody can reproduce. Fixture
            // profiles never back a headline verdict.
            if befores == 1 && afters.len() == 1 && !is_fixture_model(&before.model) {
                pairs.push((before, afters[0], compare_arms(before, afters[0])));
            }
        }
        pairs
    }

    pub fn to_json(&self) -> String {
        let arms: Vec<String> = self.arms.iter().map(Arm::to_json).collect();
        let comparisons: Vec<String> = self
            .before_after()
            .iter()
            .map(|(before, after, comparison)| {
                format!(
                    "{{\"model\":\"{}\",\"before_ms\":{},\"after_ms\":{},\"speed_ratio\":{},\"function_delta\":{},\"success_delta\":{},\"echo_delta\":{},\"tool_call_delta\":{},\"answer_delta\":{},\"adherence_delta\":{},\"cap_rate_delta\":{},\"revert_capability_delta\":{},\"revert_speed_ratio\":{},\"same_rev\":{},\"revision_committed\":{},\"verdict\":\"{:?}\",\"reason\":\"{}\",\"same_tasks\":{},\"same_conversation\":{}}}",
                    escape(&before.model),
                    json_num(comparison.before_ms, timing_is_measured(comparison.before_ms, comparison.after_ms)),
                    json_num(comparison.after_ms, timing_is_measured(comparison.before_ms, comparison.after_ms)),
                    speed_json(comparison.before_ms, comparison.after_ms, comparison.speed_ratio),
                    json_signed(comparison.function_delta, comparison.function_delta_recorded),
                    json_delta(comparison.success_delta, before.success_samples > 0 && after.success_samples > 0),
                    json_delta(comparison.echo_delta, before.echo_samples > 0 && after.echo_samples > 0),
                    json_delta(comparison.tool_call_delta, before.tool_call_samples > 0 && after.tool_call_samples > 0),
                    json_delta(comparison.answer_delta, before.answer_samples > 0 && after.answer_samples > 0),
                    json_delta(comparison.adherence_delta, before.adherence_samples > 0 && after.adherence_samples > 0),
                    json_delta(comparison.cap_rate_delta, before.cap_samples > 0 && after.cap_samples > 0),
                    json_signed(comparison.revert_function_delta, comparison.function_delta_recorded),
                    speed_json(comparison.after_ms, comparison.before_ms, comparison.revert_speed_ratio),
                    comparison.same_rev,
                    comparison.revision_committed,
                    comparison.verdict,
                    crate::events::escape(&comparison.reason),
                    comparison.same_tasks,
                    comparison.same_conversation
                )
            })
            .collect();
        let pairs = |map: &BTreeMap<String, (usize, usize)>| {
            map.iter()
                .map(|(key, (left, right))| {
                    format!("\"{}\":[{},{}]", escape(key), left, right)
                })
                .collect::<Vec<_>>()
                .join(",")
        };
        let analysis = &self.analysis;
        format!(
            "{{\"arms\":[{}],\"before_after\":[{}],\"analysis\":{{\"ground_truth_judged\":{},\"judge_truth_matches\":{},\"judge_false_accepts\":{},\"judge_false_rejects\":{},\"judge_unparsed\":{},\"model_completions\":{},\"assisted_completions\":{},\"worker_correct\":{},\"worker_wrong\":{},\"worker_by_task\":{{{}}},\"completion_by_task\":{{{}}},\"ground_truth_by_task\":{{{}}}}}}}",
            arms.join(","),
            comparisons.join(","),
            analysis.ground_truth_judged,
            analysis.judge_truth_matches,
            analysis.judge_false_accepts,
            analysis.judge_false_rejects,
            analysis.judge_unparsed,
            analysis.model_completions,
            analysis.assisted_completions,
            analysis.worker_correct,
            analysis.worker_wrong,
            pairs(&analysis.worker_by_task),
            pairs(&analysis.completion_by_task),
            pairs(&analysis.ground_truth_by_task)
        )
    }

    pub fn render_table(&self) -> String {
        let mut out = String::from(
            "BENCHMARK\n=========\nmodel            tag      conversation                     rounds  added  mean    median  min     max     probe/evolve/answer (avg)  prompt_tok  completion_tok  call_ms  success  tool_ok  echo  answer  ctx%  adhere  incomplete\n",
        );
        for arm in &self.arms {
            out.push_str(&format!(
                "{:<16} {:<8} {:<31} {:<7} {:<6} {:<7} {:<7} {:<7} {:<7} {}  {:<11} {:<14} {:<7} {:<7}      {:<7}        {:<7}        {:<7}        {}      {:<7}      {:<7}\n",
                format!(
                    "{}{}",
                    arm.model,
                    if is_fixture_model(&arm.model) { "*" } else { "" }
                ),
                arm.tag,
                arm.conversation,
                arm.rounds,
            if arm.functions_added_recorded {
                arm.functions_added.to_string()
            } else {
                "not measured".to_string()
            },
                timing_cell(arm.mean_ms, arm.timing_samples, arm.rounds),
                timing_cell(arm.median_ms, arm.timing_samples, arm.rounds),
                timing_cell(arm.min_ms, arm.timing_samples, arm.rounds),
                timing_cell(arm.max_ms, arm.timing_samples, arm.rounds),
                phase_cell(arm.avg_probe_ms, arm.avg_evolve_ms, arm.avg_answer_ms, arm.probe_ms_recorded, arm.evolve_ms_recorded, arm.answer_ms_recorded),
                recorded_cell(arm.prompt_tokens, arm.tokens_recorded),
                recorded_cell(arm.completion_tokens, arm.tokens_recorded),
                recorded_cell(arm.avg_call_ms, arm.call_ms_recorded),
                rate_cell(arm.success_rate, arm.success_samples),
                rate_cell(arm.tool_call_success_rate, arm.tool_call_samples),
                rate_cell(arm.echo_rate, arm.echo_samples),
                rate_cell(arm.answer_rate, arm.answer_samples),
            if arm.context_pct_recorded {
                arm.context_pct.to_string()
            } else {
                "not measured".to_string()
            },
                rate_cell(arm.adherence_rate, arm.adherence_samples),
                rate_cell(arm.incomplete_rate, arm.cap_samples)
            ));
        }
        let pairs = self.before_after();
        if pairs.is_empty() {
            out.push_str("  no before/after pair yet -- run the same tasks with --tag before, edit, then --tag after\n");
        }
        let real_arms = self
            .arms
            .iter()
            .filter(|arm| !is_fixture_model(&arm.model))
            .count();
        out.push_str(&format!(
            "  data coverage: real-model arms {}, fixture/demo arms {} (*), real pairs {}\n",
            real_arms,
            self.arms.len() - real_arms,
            pairs.len()
        ));
        for (before, _after, comparison) in pairs {
            let note = if !comparison.same_tasks {
                " (different task sets -- not comparable)".to_string()
            } else if !comparison.revision_committed {
                " (revision not a clean git commit -- no verdict)".to_string()
            } else if comparison.verdict == Verdict::InsufficientData {
                " (no claim is made)".to_string()
            } else if comparison.verdict == Verdict::Unstable {
                " (timing spread above 3x -- rerun for a stable comparison)".to_string()
            } else if comparison.same_rev {
                if comparison.success_delta.abs() > 0.01
                    || comparison.echo_delta.abs() > 0.01
                    || comparison.tool_call_delta.abs() > 0.01
                    || comparison.answer_delta.abs() > 0.01
                    || comparison.adherence_delta.abs() > 0.01
                    || comparison.cap_rate_delta.abs() > 0.01
                    || comparison.function_delta != 0
                {
                    " (same harness revision -- quality difference not attributable to the harness)"
                        .to_string()
                } else {
                    " (same harness revision -- timing difference is caching/warmup)".to_string()
                }
            } else {
                String::new()
            };
            out.push_str(&format!(
                "  {} before -> after [{}]: functions {:+}, speed {} -> {} {}, verdict {:?} ({}){}\n",
                before.model, before.tasks.join(","), signed_cell(comparison.function_delta, comparison.function_delta_recorded),
                speed_endpoint(comparison.before_ms), speed_endpoint(comparison.after_ms), speed_label(comparison.before_ms, comparison.after_ms), comparison.verdict, comparison.reason, note
            ));
            out.push_str(&format!(
                "    keep: functions {:+}, speed {}, success {} | revert: functions {:+}, speed {}, success {}\n",
                signed_cell(comparison.function_delta, comparison.function_delta_recorded), speed_label(comparison.before_ms, comparison.after_ms), signed_rate_cell(comparison.success_delta, comparison.success_delta_recorded),
                signed_cell(comparison.revert_function_delta, comparison.function_delta_recorded), speed_label(comparison.after_ms, comparison.before_ms), signed_rate_cell(-comparison.success_delta, comparison.success_delta_recorded)
            ));
        }
        out
    }

    /// Data-driven Markdown for an article. Every number comes from the log.
    pub fn render_article(&self, title: &str, tasks: &[String]) -> String {
        let mut out = String::new();
        out.push_str(&format!("# {}\n\n", title));
        out.push_str("## Method\n\n");
        out.push_str(
            "Each round shows a task brief and the current harness inventory to a model, \
             records the functions it declares, synthesizes those functions, then asks for \
             its answer. Probe, evolve, answer and total milliseconds are measured by the \
             shell and appended to an audit log. Benchmarks below are derived from that log, \
             not from a second run.\n\n",
        );
        out.push_str("Tasks used: ");
        out.push_str(&tasks.join(", "));
        out.push_str("\n\n## Results\n\n");
        out.push_str("| Model | Rounds | Functions added | Mean ms | Median ms | Min ms | Max ms |\n");
        out.push_str("|---|---:|---:|---:|---:|---:|---:|\n");
        for arm in &self.arms {
            out.push_str(&format!(
                "| {}{} ({}) | {} | {} | {} | {} | {} | {} |\n",
                arm.model,
                if is_fixture_model(&arm.model) { " (fixture)" } else { "" },
                arm.tag, arm.rounds, if arm.functions_added_recorded { arm.functions_added.to_string() } else { "not measured".to_string() },
                timing_cell(arm.mean_ms, arm.timing_samples, arm.rounds),
                timing_cell(arm.median_ms, arm.timing_samples, arm.rounds), timing_cell(arm.min_ms, arm.timing_samples, arm.rounds), timing_cell(arm.max_ms, arm.timing_samples, arm.rounds)
            ));
        }
        out.push('\n');
        out.push_str("## Variance\n\n");
        out.push_str("| Model | Tag | Samples | IQR ms | Min ms | Median ms | Max ms |\n");
        out.push_str("|---|---|---:|---:|---:|---:|---:|\n");
        for arm in &self.arms {
            let spread = if arm.durations.len() >= 2 {
                iqr(&arm.durations)
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "not measured".to_string())
            } else {
                "n=1".to_string()
            };
            out.push_str(&format!(
                "| {}{} | {} | {} | {} | {} | {} | {} |\n",
                arm.model,
                if is_fixture_model(&arm.model) { " (fixture)" } else { "" },
                arm.tag,
                arm.durations.len(),
                spread,
                arm.min_ms,
                arm.median_ms,
                arm.max_ms
            ));
        }
        out.push('\n');
        let pairs = self.before_after();
        let pair_count = pairs.len();
        if pairs.is_empty() {
            out.push_str(
                "No before/after pair was recorded for the same model and task set, so no change claim is made.\n",
            );
        }
        for (before, after, comparison) in pairs {
            let note = if !comparison.same_tasks {
                format!(
                    " ({} ran [{}], after ran [{}]) -- not comparable",
                    before.model,
                    before.tasks.join(", "),
                    after.tasks.join(", ")
                )
            } else if comparison.verdict == Verdict::InsufficientData {
                " -- no claim is made".to_string()
            } else if comparison.verdict == Verdict::Unstable {
                " -- timing spread above 3x, so no claim is made".to_string()
            } else if !comparison.revision_committed {
                " -- revision is not a clean git commit, so no claim is made".to_string()
            } else if comparison.same_rev {
                if comparison.success_delta.abs() > 0.01
                    || comparison.echo_delta.abs() > 0.01
                    || comparison.tool_call_delta.abs() > 0.01
                    || comparison.answer_delta.abs() > 0.01
                    || comparison.adherence_delta.abs() > 0.01
                    || comparison.cap_rate_delta.abs() > 0.01
                    || comparison.function_delta != 0
                {
                    " -- same harness revision, so the quality difference is not attributable"
                        .to_string()
                } else {
                    " -- same harness revision, so the timing difference is caching/warmup".to_string()
                }
            } else {
                String::new()
            };
            out.push_str(&format!(
                "- {} before -> after on [{}]: capability {:+}, speed {} -> {} {}, **{:?}** -- {}{}\n",
                before.model, before.tasks.join(", "), signed_cell(comparison.function_delta, comparison.function_delta_recorded),
                speed_endpoint(comparison.before_ms), speed_endpoint(comparison.after_ms), speed_label(comparison.before_ms, comparison.after_ms), comparison.verdict, comparison.reason, note
            ));
            out.push_str(&format!(
                "  - keep: capability {:+}, speed {}, success {}; revert: capability {:+}, speed {}, success {}\n",
                signed_cell(comparison.function_delta, comparison.function_delta_recorded), speed_label(comparison.before_ms, comparison.after_ms), signed_rate_cell(comparison.success_delta, comparison.success_delta_recorded),
                signed_cell(comparison.revert_function_delta, comparison.function_delta_recorded), speed_label(comparison.after_ms, comparison.before_ms), signed_rate_cell(-comparison.success_delta, comparison.success_delta_recorded)
            ));
        }
        let real_arms = self
            .arms
            .iter()
            .filter(|arm| !is_fixture_model(&arm.model))
            .count();
        let fixture_arms = self.arms.len() - real_arms;
        out.push_str("\n## Data coverage\n\n");
        out.push_str(&format!(
            "- real-model arms: {}; fixture/demo arms: {}\n",
            real_arms, fixture_arms
        ));
        out.push_str(&format!(
            "- real before/after pairs: {}; fixture legs excluded from verdicts: {}\n",
            pair_count, fixture_arms
        ));
        // A false accept is a parsed pair and a disagreement: it belongs in
        // the agreement denominator, not outside it.
        let parsed = self.analysis.judge_agreements
            + self.analysis.judge_disagreements
            + self.analysis.judge_false_accepts;
        out.push_str("\n## Judge agreement\n\n");
        if parsed == 0 {
            out.push_str("No parsed second-judge reviews yet, so no agreement rate is claimed.\n");
        } else {
            let disagreements =
                self.analysis.judge_disagreements + self.analysis.judge_false_accepts;
            out.push_str(&format!(
                "- parsed second reviews: {} agree, {} disagree ({} false accepts); agreement {:.0}% ({}/{}); unparsed: {}\n",
                self.analysis.judge_agreements,
                disagreements,
                self.analysis.judge_false_accepts,
                self.analysis.judge_agreements as f64 * 100.0 / parsed as f64,
                self.analysis.judge_agreements,
                parsed,
                self.analysis.judge_unparsed
            ));
        }
        out.push_str("\n## Ground truth\n\n");
        if self.analysis.ground_truth_judged == 0 {
            out.push_str("No ground-truth verdicts recorded yet.\n");
        } else {
            out.push_str("- The deterministic verifier is the trusted correctness judge.\n");
            let compared = self.analysis.judge_agreements
                + self.analysis.judge_disagreements
                + self.analysis.judge_false_accepts
                + self.analysis.judge_false_rejects
                + self.analysis.judge_unparsed;
            let advisory_denominator = if compared > 0 {
                compared
            } else {
                self.analysis.ground_truth_judged
            };
            let compared_note = if compared > 0 { " compared" } else { "" };
            out.push_str(&format!(
                "- The model second judge is advisory: matched ground truth {} of {}{} ({:.0}%).\n",
                self.analysis.judge_truth_matches,
                advisory_denominator,
                compared_note,
                self.analysis.judge_truth_matches as f64 * 100.0
                    / advisory_denominator.max(1) as f64
            ));
            out.push_str(&format!(
                "- second judge: false accepts: {}; false rejects: {}; unparsed: {}\n",
                self.analysis.judge_false_accepts,
                self.analysis.judge_false_rejects,
                self.analysis.judge_unparsed
            ));
            let compared = self.analysis.judge_agreements
                + self.analysis.judge_disagreements
                + self.analysis.judge_false_accepts
                + self.analysis.judge_false_rejects
                + self.analysis.judge_unparsed;
            out.push_str(&format!(
                "- second judge compared {} verdicts: {} agreements, {} disagreements\n",
                compared, self.analysis.judge_agreements, self.analysis.judge_disagreements
            ));
            out.push_str(&format!(
                "- ground-truth verdicts: {}; second judge matched: {} ({:.0}% of {}{})\n",
                self.analysis.ground_truth_judged,
                self.analysis.judge_truth_matches,
                self.analysis.judge_truth_matches as f64 * 100.0
                    / advisory_denominator.max(1) as f64,
                advisory_denominator,
                compared_note
            ));
        }
        out.push_str("\n## Worker capability\n\n");
        out.push_str(&format!(
            "- model completions: {}; harness-assisted completions: {}\n",
            self.analysis.model_completions, self.analysis.assisted_completions
        ));
        out.push_str(&format!(
            "- tool-assisted completions: {} ({} calls, {} unusable, {} task-filled)\n",
            self.analysis.tool_completions,
            self.analysis.tool_calls,
            self.analysis.tool_call_failures,
            self.analysis.tool_filled
        ));
        out.push_str(&format!(
            "- worker answers against ground truth: {} correct, {} wrong\n",
            self.analysis.worker_correct, self.analysis.worker_wrong
        ));
        let worker_judged = self.analysis.worker_correct + self.analysis.worker_wrong;
        if worker_judged == 0 {
            out.push_str("- worker success rate: no unassisted verdicts yet\n");
        } else {
            out.push_str(&format!(
                "- worker success rate: {:.0}% ({}/{})\n",
                self.analysis.worker_correct as f64 * 100.0 / worker_judged as f64,
                self.analysis.worker_correct,
                worker_judged
            ));
        }
        if !self.analysis.completion_by_task.is_empty() {
            let total = self.analysis.completion_by_task.len();
            let unmeasured = self
                .analysis
                .completion_by_task
                .values()
                .filter(|(model, _)| *model == 0)
                .count();
            out.push_str(&format!(
                "- tasks with no unassisted worker answer: {} of {}\n",
                unmeasured, total
            ));
        }
        if !self.analysis.worker_by_task.is_empty() {
            out.push_str("\n| Task | Worker answers | Correct | Success |\n");
            out.push_str("|---|---:|---:|---:|\n");
            for (task, (correct, wrong)) in &self.analysis.worker_by_task {
                let judged = correct + wrong;
                out.push_str(&format!(
                    "| {} | {} | {} | {:.0}% |\n",
                    task,
                    judged,
                    correct,
                    *correct as f64 * 100.0 / judged as f64
                ));
            }
        }
        if !self.analysis.completion_by_task.is_empty() {
            out.push_str("\n| Task | Model completions | Harness-assisted |\n");
            out.push_str("|---|---:|---:|\n");
            for (task, (model, assisted)) in &self.analysis.completion_by_task {
                out.push_str(&format!("| {} | {} | {} |\n", task, model, assisted));
            }
        }
        if !self.analysis.ground_truth_by_task.is_empty() {
            out.push_str("\n| Task | Ground-truth verdicts | Second judge matched |\n");
            out.push_str("|---|---:|---:|\n");
            for (task, (judged, matched)) in &self.analysis.ground_truth_by_task {
                let pct = if *judged > 0 {
                    format!("{}%", matched * 100 / judged)
                } else {
                    "n/a".to_string()
                };
                out.push_str(&format!(
                    "| {} | {} | {} ({}) |\n",
                    task, judged, matched, pct
                ));
            }
        }
        // Per-model ranking: capability/success first, then speed.
        let mut by_model: BTreeMap<String, Vec<&Arm>> = BTreeMap::new();
        for arm in &self.arms {
            by_model.entry(arm.model.clone()).or_default().push(arm);
        }
        if by_model.len() > 1 {
            out.push_str("\n## Docked models\n\n");
            out.push_str("| Model | Rounds | Success | Echo | Tool OK | Median ms |\n");
            out.push_str("|---|---:|---:|---:|---:|---:|\n");
            let mut rows: Vec<(String, usize, f64, f64, f64, Option<u128>, usize, usize, usize)> = Vec::new();
            for (model, arms) in by_model {
                let rounds: usize = arms.iter().map(|arm| arm.rounds).sum();
                let success_total: usize = arms.iter().map(|arm| arm.success_samples).sum();
                let tool_total: usize = arms.iter().map(|arm| arm.tool_call_samples).sum();
                let echo_total: usize = arms.iter().map(|arm| arm.echo_samples).sum();
                let weighted = |rate: fn(&Arm) -> f64, samples: fn(&Arm) -> usize, total: usize| -> f64 {
                    if total == 0 {
                        0.0
                    } else {
                        arms.iter().map(|arm| rate(arm) * samples(arm) as f64).sum::<f64>() / total as f64
                    }
                };
                let success = weighted(|arm| arm.success_rate, |arm| arm.success_samples, success_total);
                let tool = weighted(|arm| arm.tool_call_success_rate, |arm| arm.tool_call_samples, tool_total);
                let echo = weighted(|arm| arm.echo_rate, |arm| arm.echo_samples, echo_total);
                let durations: Vec<u128> = arms
                    .iter()
                    .map(|arm| arm.median_ms)
                    .filter(|ms| *ms > 0)
                    .collect();
                let median = (!durations.is_empty()).then(|| median(&durations));
                rows.push((model, rounds, success, echo, tool, median, success_total, echo_total, tool_total));
            }
            rows.sort_by(|a, b| {
                b.2.partial_cmp(&a.2)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| match (a.5, b.5) {
                        (Some(x), Some(y)) => x.cmp(&y),
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (None, None) => std::cmp::Ordering::Equal,
                    })
            });
            for (model, rounds, success, echo, tool, median, success_total, echo_total, tool_total) in rows {
                out.push_str(&format!(
                    "| {}{} | {} | {} | {} | {} | {} |\n",
                    model,
                    if is_fixture_model(&model) { " (fixture)" } else { "" },
                    rounds,
                    rate_cell(success, success_total),
                    rate_cell(echo, echo_total),
                    rate_cell(tool, tool_total),
                    match median {
                        Some(ms) => ms.to_string(),
                        None => "not measured".to_string(),
                    }
                ));
            }
        }

        out.push_str("\n## Harness evolution\n\n");
        out.push_str(&format!(
            "Functions ever requested ({}): {}\n\n",
            self.analysis.all_functions.len(),
            self.analysis.all_functions.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
        out.push_str(&format!(
            "Shared across models: {}\n\n",
            self.analysis.shared.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
        if !self.analysis.ai.is_empty() {
            out.push_str("## AI review of blind responses\n\n");
            for entry in &self.analysis.ai {
                let review = &entry.review;
                out.push_str(&format!(
                    "- conversation {} | subject {} | judge {} | verdict {:?} | score {:?} | confidence {:?}\n",
                    entry.conversation,
                    entry.subject,
                    entry.judge,
                    review.verdict,
                    review.score,
                    review.confidence
                ));
                if !review.verdict_reason.is_empty() {
                    out.push_str(&format!("  - VERDICT REASON {}\n", review.verdict_reason));
                }
                if !review.score_reason.is_empty() {
                    out.push_str(&format!("  - SCORE REASON {}\n", review.score_reason));
                }
                for (capability, why) in &review.needs {
                    out.push_str(&format!("  - ADD {} -- {}\n", capability, why));
                }
                for (element, why) in &review.drops {
                    out.push_str(&format!("  - REMOVE {} -- {}\n", element, why));
                }
                for (element, behaviour, why) in &review.edits {
                    out.push_str(&format!("  - EDIT {} -> {} -- {}\n", element, behaviour, why));
                }
                for (observed, expected, severity) in &review.defects {
                    out.push_str(&format!("  - DEFECT [{}] {} -> expected {}\n", severity, observed, expected));
                }
                for (what, evidence) in &review.strengths {
                    out.push_str(&format!("  - STRENGTH {} (evidence: {})\n", what, evidence));
                }
                for (risk, mitigation) in &review.risks {
                    out.push_str(&format!("  - RISK {} -- mitigation: {}\n", risk, mitigation));
                }
                for evidence in &review.evidence {
                    out.push_str(&format!("  - EVIDENCE {}\n", evidence));
                }
            }
            out.push('\n');
        }

        if !self.analysis.autopilot_cycles.is_empty() {
            out.push_str("\n## Autonomous sessions\n\n");
            out.push_str("| Cycle | Verdict | Reason | Prompt tok | Completion tok | Call ms | Keep last | Added |\n");
            out.push_str("|---:|---|---|---:|---:|---:|---:|---|\n");
            for cycle in &self.analysis.autopilot_cycles {
                out.push_str(&format!(
                    "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
                    cycle.round,
                    cycle.verdict,
                    if cycle.reason_recorded {
                        cycle.reason.clone()
                    } else {
                        "not measured".to_string()
                    },
                    if cycle.prompt_tokens_recorded { cycle.prompt_tokens.to_string() } else { "not measured".to_string() },
                    if cycle.completion_tokens_recorded { cycle.completion_tokens.to_string() } else { "not measured".to_string() },
                    if cycle.call_ms_recorded { cycle.call_ms.to_string() } else { "not measured".to_string() },
                    if cycle.keep_last_recorded { cycle.keep_last.to_string() } else { "not measured".to_string() },
                    if cycle.added_recorded {
                        cycle.added.join(",")
                    } else {
                        "not measured".to_string()
                    }
                ));
            }
        }

        if !self.analysis.self_tests.is_empty() {
            out.push_str("\n## Generated test verification\n\n");
            out.push_str("| Cycle | Test | Passed | Capability verified | Duration ms |\n|---:|---|---|---|---:|\n");
            for test in &self.analysis.self_tests {
                out.push_str(&format!(
                    "| {} | {} | {} | {} | {} |\n",
                    test.round,
                    test.test_file,
                    match test.passed {
                        Some(value) => value.to_string(),
                        None => "not measured".to_string(),
                    },
                    match test.capability_verified {
                        Some(value) => value.to_string(),
                        None => "not measured".to_string(),
                    },
                    match test.test_ms {
                        Some(ms) => ms.to_string(),
                        None => "not measured".to_string(),
                    }
                ));
            }
        }

        out.push_str(&format!(
            "\n## Wave trend\n\n{}\n",
            trend_summary(&self.analysis.autopilot_cycles)
        ));

        out.push_str("## Findings\n\n");
        for finding in &self.analysis.findings {
            out.push_str(&format!("- {}\n", finding));
        }
        out.push_str("\nReproduce with `harness-lab demo --dir <lab> --model <name>`, \
                     then `harness-lab benchmark --dir <lab>` and `harness-lab article --dir <lab> --out article.md`.\n");
        out
    }
}

/// A refused verdict means the measurement was inconclusive, not that the
/// change was bad. Such a leg should be re-measured instead of concluded.
pub fn needs_remasure(verdict: Verdict) -> bool {
    matches!(
        verdict,
        Verdict::Unstable
            | Verdict::InsufficientData
            | Verdict::NoChange
            | Verdict::Uncommitted
            | Verdict::Incomparable
    )
}

/// Overall direction across autopilot waves: scores, token cost and added
/// capabilities. Pure so the article can render it without another model call.
pub fn trend_summary(cycles: &[crate::analyze::AutopilotCycle]) -> String {
    if cycles.is_empty() {
        return "no autopilot cycles recorded".to_string();
    }
    // Early cycles predate the judge score and record 0. Comparing those
    // placeholders with real scores made the trend read "0 -> 6"; only real
    // scores describe direction.
    let scored: Vec<&crate::analyze::AutopilotCycle> =
        cycles.iter().filter(|cycle| cycle.score_recorded).collect();
    let score_trend = if scored.len() >= 2 {
        let score_change = scored[scored.len() - 1].score as i64 - scored[0].score as i64;
        let judge_keys: std::collections::BTreeSet<&str> = scored
            .iter()
            .map(|cycle| cycle.judge.as_str())
            .filter(|judge| !judge.is_empty())
            .collect();
        let comparable = judge_keys.len() == 1
            && scored.iter().all(|cycle| cycle.judge == *judge_keys.iter().next().unwrap());
        let direction = if !comparable {
            "uncomparable judges"
        } else if score_change > 0 {
            "improving"
        } else if score_change < 0 {
            "degrading"
        } else {
            "stable"
        };
        format!(
            "score {} -> {} ({})",
            scored[0].score,
            scored[scored.len() - 1].score,
            direction
        )
    } else if scored.len() == 1 {
        format!("score {} (only one scored wave)", scored[0].score)
    } else {
        "score not yet scored by a judge".to_string()
    };
    // Token counts are measurements, not placeholders: an absent count is
    // stored as 0 and must not create a direction claim.
    let measured: Vec<&crate::analyze::AutopilotCycle> = cycles
        .iter()
        .filter(|cycle| cycle.prompt_tokens_recorded)
        .collect();
    // Unknown judges are not comparable: a direction would be a claim about
    // raters we cannot identify, exactly like the score trend.
    let token_judge = measured
        .first()
        .and_then(|cycle| (!cycle.judge.is_empty()).then_some(cycle.judge.as_str()));
    let tokens_comparable = token_judge.is_some()
        && measured.iter().all(|cycle| cycle.judge == token_judge.unwrap());
    let token_trend = if measured.len() >= 2 {
        if !tokens_comparable {
            format!(
                "tokens {} -> {} (uncomparable judges)",
                measured[0].prompt_tokens,
                measured[measured.len() - 1].prompt_tokens
            )
        } else {
            let token_change = measured[measured.len() - 1].prompt_tokens as i64
                - measured[0].prompt_tokens as i64;
            let token_direction = if token_change > 0 {
                "growing"
            } else if token_change < 0 {
                "shrinking"
            } else {
                "stable"
            };
            let token_delta = if token_change >= 0 {
                format!("+{}", token_change)
            } else {
                token_change.to_string()
            };
            format!(
                "tokens {} -> {} ({} ({}))",
                measured[0].prompt_tokens,
                measured[measured.len() - 1].prompt_tokens,
                token_direction,
                token_delta
            )
        }
    } else if measured.len() == 1 {
        format!("tokens {} (only one measured wave)", measured[0].prompt_tokens)
    } else {
        "token cost not yet measured".to_string()
    };
    // A wave that re-declares an existing capability is not progress; count
    // both the raw declarations and the distinct capabilities they produced.
    let measured_cycles: Vec<&crate::analyze::AutopilotCycle> = cycles
        .iter()
        .filter(|cycle| cycle.added_recorded)
        .collect();
    let declarations_recorded = !measured_cycles.is_empty();
    let declarations: usize = measured_cycles.iter().map(|cycle| cycle.added.len()).sum();
    let distinct: BTreeSet<&str> = measured_cycles
        .iter()
        .flat_map(|cycle| cycle.added.iter().map(String::as_str))
        // Hash-named x + 1 fills are rejected by the conformance gate; they
        // must not inflate the article's capability count.
        .filter(|name| {
            !(name.len() > 4
                && name.starts_with("cap_")
                && name[4..].chars().all(|ch| ch.is_ascii_hexdigit()))
        })
        .collect();
    format!(
        "{} waves: {}, {}, {}",
        cycles.len(),
        score_trend,
        token_trend,
        if declarations_recorded {
            if measured_cycles.len() < cycles.len() {
                format!(
                    "{} declarations across {} of {} waves, {} distinct capabilities",
                    declarations,
                    measured_cycles.len(),
                    cycles.len(),
                    distinct.len()
                )
            } else {
                format!("{} declarations, {} distinct capabilities", declarations, distinct.len())
            }
        } else {
            "declarations not measured".to_string()
        }
    )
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

    fn arm(name: &str, added: usize, median_ms: u128) -> Arm {
        Arm {
            model: name.into(),
            tag: String::new(),
            conversation: format!("conv-{}", name),
            rev: if name == "before" {
                "0123456789abcdef:aaaaaaa:clean".into()
            } else {
                "0123456789abcdef:bbbbbbb:clean".into()
            },
            tasks: vec!["t".into()],
            rounds: 3,
            functions_added: added,
            functions_added_recorded: true,
            functions_final: added,
            functions_final_recorded: true,
            total_ms: median_ms * 3,
            mean_ms: median_ms,
            median_ms,
            min_ms: median_ms,
            max_ms: median_ms,
            durations: if median_ms == 0 { vec![] } else { vec![median_ms; 3] },
            avg_probe_ms: 0,
            probe_ms_recorded: false,
            evolve_ms_recorded: false,
            answer_ms_recorded: false,
            call_ms_recorded: false,
            avg_evolve_ms: 0,
            avg_answer_ms: 0,
            prompt_tokens: 0,
            tokens_recorded: true,
            completion_tokens: 0,
            avg_call_ms: 0,
            success_samples: 3,
            tool_call_samples: 3,
            echo_samples: 3,
            timing_samples: if median_ms == 0 { 0 } else { 3 },
            answer_samples: 3,
            adherence_samples: 3,
            cap_samples: 3,
            success_rate: 1.0,
            tool_call_success_rate: 1.0,
            echo_rate: 0.0,
            answer_rate: 0.0,
            context_pct: 0,
            context_pct_recorded: true,
            adherence_rate: 1.0,
            incomplete_rate: 0.0,
            cap_rate: 0.0,
        }
    }

    #[test]
    fn supplementary_events_do_not_become_benchmark_arms() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":1,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"total_ms\":10,\"success\":\"true\"}}".to_string(),
            "{\"round\":2,\"kind\":\"incomplete_summary\",\"model\":\"m\",\"payload\":{\"conversation\":\"c\"}}".to_string(),
        ];
        let report = summarize(&lines);
        assert_eq!(report.arms.len(), 1, "{:?}", report.arms.iter().map(|a| (&a.model, a.rounds)).collect::<Vec<_>>());
        assert_eq!(report.arms[0].rounds, 1);
        assert!((report.arms[0].success_rate - 1.0).abs() < 1e-9);
    }

    #[test]
    fn summarize_cap_rate_counts_task_step_conversations_without_round_start() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"task_step\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"C1\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":2,\"kind\":\"task_step\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"C2\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":3,\"kind\":\"task_completed\",\"model\":\"m\",\"payload\":{\"conversation\":\"C1\"}}".to_string(),
            "{\"round\":4,\"kind\":\"task_incomplete\",\"model\":\"m\",\"payload\":{\"conversation\":\"C2\"}}".to_string(),
        ];
        let report = summarize(&lines);
        assert_eq!(report.arms.len(), 1);
        assert!((report.arms[0].cap_rate - 0.5).abs() < 1e-9, "{:?}", report.arms[0]);
    }

    #[test]
    fn arm_echo_rate_ignores_unrecorded_echo_status() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":1,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"echo_detected\":\"true\",\"total_ms\":100}}".to_string(),
            "{\"round\":2,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":2,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"total_ms\":100}}".to_string(),
        ];
        let report = summarize(&lines);
        assert!((report.arms[0].echo_rate - 1.0).abs() < 1e-9, "{:?}", report.arms[0].echo_rate);
    }

    #[test]
    fn tool_call_failure_is_not_erased_by_later_success() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"needs_declared","model":"m","payload":{"tool_calls":["missing"],"tool_call_success":"false"}}"#.to_string(),
            r#"{"round":1,"kind":"agent_response","model":"m","payload":{"tool_calls":[],"tool_call_success":"true"}}"#.to_string(),
        ];
        let report = summarize(&lines);
        assert!((report.arms[0].tool_call_success_rate - 0.0).abs() < 1e-9, "{:?}", report.arms[0].tool_call_success_rate);
        assert!(report.analysis.findings.iter().any(|f| f.contains("tool call was not available")), "{:?}", report.analysis.findings);
    }

    #[test]
    fn partial_token_coverage_is_not_published_as_an_arm_total() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":10,"prompt_tokens_total":100}}"#.to_string(),
            r#"{"round":2,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":2,"kind":"round_end","model":"m","payload":{"total_ms":10}}"#.to_string(),
        ];
        let arm = &summarize(&lines).arms[0];
        assert!(!arm.tokens_recorded);
        assert!(arm.to_json().contains("\"prompt_tokens\":null"));
    }

    #[test]
    fn partial_additions_coverage_is_not_published_as_a_full_arm_count() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"functions_added","model":"m","payload":{"added":["a","b"]}}"#.to_string(),
            r#"{"round":2,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
        ];
        let json = summarize(&lines).to_json();
        assert!(json.contains("\"functions_added\":null"), "{}", json);
    }

    #[test]
    fn unlogged_additions_are_not_published_as_zero_added() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"needs_declared","model":"m","payload":{"names":["add"]}}"#.to_string(),
        ];
        let report = summarize(&lines);
        let json = report.to_json();
        assert!(json.contains("\"functions_added\":null"), "{}", json);
        assert!(json.contains("\"functions_added_recorded\":false"), "{}", json);
        let article = report.render_article("t", &[]);
        let row = article.lines().find(|line| line.starts_with("| m (before)")).unwrap_or("");
        assert!(row.contains("not measured"), "{}", row);
    }

    #[test]
    fn arm_json_marks_unmeasured_rates_as_null() {
        let lines = vec![r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string()];
        let json = summarize(&lines).to_json();
        for rate in ["success_rate", "tool_call_success_rate", "echo_rate", "answer_rate", "adherence_rate", "incomplete_rate", "cap_rate"] {
            assert!(json.contains(&format!("\"{}\":null", rate)), "{}", json);
        }
    }

    #[test]
    fn arm_json_marks_unmeasured_total_ms_as_null() {
        let lines = vec![r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string()];
        let json = summarize(&lines).to_json();
        assert!(json.contains("\"total_ms\":null"), "{}", json);
    }

    #[test]
    fn arm_json_marks_unmeasured_token_counts_as_null() {
        let bare = vec![r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string()];
        let json = summarize(&bare).to_json();
        assert!(json.contains("\"prompt_tokens\":null"), "{}", json);
        assert!(json.contains("\"completion_tokens\":null"), "{}", json);
        let mut measured = bare.clone();
        measured.push(r#"{"round":1,"kind":"round_end","model":"m","payload":{"prompt_tokens_total":288,"completion_tokens_total":105}}"#.to_string());
        let json = summarize(&measured).to_json();
        assert!(json.contains("\"prompt_tokens\":288"), "{}", json);
        assert!(json.contains("\"completion_tokens\":105"), "{}", json);
    }

    #[test]
    fn arm_json_marks_unmeasured_final_inventory_as_null() {
        let lines = vec![r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string()];
        let json = summarize(&lines).to_json();
        assert!(json.contains("\"functions_final\":null"), "{}", json);
        assert!(json.contains("\"functions_final_recorded\":false"), "{}", json);
    }

    #[test]
    fn arm_json_marks_unmeasured_context_pct_as_null() {
        let lines = vec![r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string()];
        let json = summarize(&lines).to_json();
        assert!(json.contains("\"context_pct\":null"), "{}", json);
        assert!(!json.contains("\"context_pct\":0"), "{}", json);
        let mut measured = lines.clone();
        measured.push(r#"{"round":1,"kind":"needs_declared","model":"m","payload":{"context_pct":42}}"#.to_string());
        let json = summarize(&measured).to_json();
        assert!(json.contains("\"context_pct\":42"), "{}", json);
    }

    #[test]
    fn recorded_zero_round_duration_is_a_timing_sample() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":0}}"#.to_string(),
        ];
        let arm = &summarize(&lines).arms[0];
        assert_eq!(arm.timing_samples, 1, "{:?}", arm.timing_samples);
        assert_eq!(arm.median_ms, 0, "{:?}", arm.median_ms);
        assert!(arm.to_json().contains("\"median_ms\":0"));
    }

    #[test]
    fn recorded_zero_phase_ms_is_published_not_null() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"needs_declared","model":"m","payload":{"probe_ms":0,"model_call_ms":0}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":100}}"#.to_string(),
        ];
        let json = summarize(&lines).to_json();
        assert!(json.contains("\"avg_probe_ms\":0"), "{}", json);
        assert!(json.contains("\"avg_call_ms\":0"), "{}", json);
    }

    #[test]
    fn partial_phase_measurement_does_not_publish_unmeasured_phases_as_zero() {
        let mut a = arm("a", 1, 100);
        a.avg_probe_ms = 1;
        a.probe_ms_recorded = true;
        let json = BenchmarkReport { arms: vec![a.clone()], analysis: crate::analyze::analyze(&[]) }.to_json();
        assert!(json.contains("\"avg_probe_ms\":1"), "{}", json);
        assert!(json.contains("\"avg_evolve_ms\":null"), "{}", json);
        assert!(json.contains("\"avg_answer_ms\":null"), "{}", json);
        let table = BenchmarkReport { arms: vec![a], analysis: crate::analyze::analyze(&[]) }.render_table();
        assert!(!table.contains("1/0/0 ms"), "{}", table);
    }

    #[test]
    fn arm_json_marks_unmeasured_phase_averages_as_null() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":100}}"#.to_string(),
        ];
        let json = summarize(&lines).to_json();
        assert!(json.contains("\"avg_probe_ms\":null"), "{}", json);
        assert!(!json.contains("\"avg_probe_ms\":0"), "{}", json);
    }

    #[test]
    fn arm_json_publishes_timing_sample_count() {
        let report = BenchmarkReport { arms: vec![arm("before", 1, 100)], analysis: crate::analyze::analyze(&[]) };
        let json = report.to_json();
        assert!(json.contains("\"timing_samples\":3"), "{}", json);
    }

    #[test]
    fn arm_json_publishes_rate_sample_counts() {
        let report = BenchmarkReport { arms: vec![arm("before", 1, 100)], analysis: crate::analyze::analyze(&[]) };
        let json = report.to_json();
        assert!(json.contains("\"success_samples\":3"), "{}", json);
        assert!(json.contains("\"echo_samples\":3"), "{}", json);
        assert!(json.contains("\"tool_call_samples\":3"), "{}", json);
        assert!(json.contains("\"answer_samples\":3"), "{}", json);
        assert!(json.contains("\"adherence_samples\":3"), "{}", json);
        assert!(json.contains("\"cap_samples\":3"), "{}", json);
    }

    #[test]
    fn docked_models_rank_faster_models_before_slower_ones() {
        let mut fast = arm("fast", 1, 50);
        fast.tag = "after".into();
        let mut slow = arm("slow", 1, 100);
        slow.tag = "after".into();
        let mut unmeasured = arm("unknown", 1, 0);
        unmeasured.tag = "after".into();
        let report = BenchmarkReport { arms: vec![slow, fast, unmeasured], analysis: crate::analyze::analyze(&[]) };
        let article = report.render_article("t", &[]);
        let docked = article.split("## Docked models").nth(1).unwrap_or("");
        let fast_row = docked.lines().position(|line| line.starts_with("| fast |")).unwrap_or(usize::MAX);
        let slow_row = docked.lines().position(|line| line.starts_with("| slow |")).unwrap_or(usize::MAX);
        let unknown_row = docked.lines().position(|line| line.starts_with("| unknown |")).unwrap_or(usize::MAX);
        assert!(fast_row < slow_row && slow_row < unknown_row, "{}", docked);
    }

    #[test]
    fn docked_models_publish_rate_denominators() {
        let mut first = arm("a", 1, 100);
        first.success_rate = 1.0;
        first.echo_rate = 0.0;
        first.tool_call_success_rate = 0.0;
        first.success_samples = 1;
        first.echo_samples = 1;
        first.tool_call_samples = 1;
        let mut second = arm("a", 1, 100);
        second.success_rate = 0.0;
        second.echo_rate = 0.0;
        second.tool_call_success_rate = 0.0;
        second.success_samples = 99;
        second.echo_samples = 99;
        second.tool_call_samples = 99;
        let other = arm("b", 1, 100);
        let report = BenchmarkReport { arms: vec![first, second, other], analysis: crate::analyze::analyze(&[]) };
        let article = report.render_article("t", &[]);
        let docked = article.split("## Docked models").nth(1).unwrap_or("");
        let row = docked.lines().find(|line| line.starts_with("| a |")).unwrap_or("");
        assert!(row.contains("(1/100)"), "{:?}", row);
    }

    #[test]
    fn docked_models_rates_ignore_unrecorded_rounds() {
        let mut first = arm("a", 1, 100);
        first.success_rate = 1.0;
        first.tool_call_success_rate = 1.0;
        first.echo_rate = 0.0;
        first.success_samples = 2;
        first.echo_samples = 2;
        first.tool_call_samples = 2;
        let mut second = arm("a", 1, 100);
        second.success_rate = 0.0;
        second.echo_rate = 0.0;
        second.tool_call_success_rate = 0.0;
        second.success_samples = 0;
        second.echo_samples = 0;
        second.tool_call_samples = 0;
        let other = arm("b", 1, 100);
        let report = BenchmarkReport { arms: vec![first, second, other], analysis: crate::analyze::analyze(&[]) };
        let article = report.render_article("t", &[]);
        let docked = article.split("## Docked models").nth(1).unwrap_or("");
        let row = docked.lines().find(|line| line.starts_with("| a |")).unwrap_or("");
        assert!(row.contains("| 100% (2/2) | 0% (0/2) | 100% (2/2) |"), "{:?}", row);
    }

    #[test]
    fn arm_phase_averages_ignore_unmeasured_rounds() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"needs_declared","model":"m","payload":{"probe_ms":100,"model_call_ms":80}}"#.to_string(),
            r#"{"round":1,"kind":"functions_added","model":"m","payload":{"evolve_ms":20}}"#.to_string(),
            r#"{"round":1,"kind":"agent_response","model":"m","payload":{"answer_ms":50,"model_call_ms":20}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":170}}"#.to_string(),
            r#"{"round":2,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":2,"kind":"round_end","model":"m","payload":{"total_ms":100}}"#.to_string(),
        ];
        let arm = &summarize(&lines).arms[0];
        assert_eq!(arm.avg_probe_ms, 100, "{:?}", arm.avg_probe_ms);
        assert_eq!(arm.avg_evolve_ms, 20, "{:?}", arm.avg_evolve_ms);
        assert_eq!(arm.avg_answer_ms, 50, "{:?}", arm.avg_answer_ms);
        assert_eq!(arm.avg_call_ms, 100, "{:?}", arm.avg_call_ms);
    }

    #[test]
    fn unmeasured_comparison_prose_does_not_publish_zero_ms() {
        let mut before = arm("before", 0, 0);
        before.tag = "before".into();
        let mut after = arm("after", 0, 0);
        after.tag = "after".into();
        after.model = before.model.clone();
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        for text in [report.render_table(), report.render_article("t", &[])] {
            assert!(!text.contains("speed 0ms"), "{}", text);
            assert!(text.contains("speed not measured -> not measured"), "{}", text);
        }
    }

    #[test]
    fn trend_summary_keeps_a_recorded_zero_token_count() {
        let cycles = vec![
            crate::analyze::AutopilotCycle { round: 1, judge: "bridge/t".into(), prompt_tokens: 0, prompt_tokens_recorded: true, ..Default::default() },
            crate::analyze::AutopilotCycle { round: 2, judge: "bridge/t".into(), prompt_tokens: 50, prompt_tokens_recorded: true, ..Default::default() },
        ];
        let trend = trend_summary(&cycles);
        assert!(trend.contains("tokens 0 -> 50 (growing (+50))"), "{}", trend);
    }

    #[test]
    fn trend_summary_keeps_a_recorded_zero_score() {
        let cycles = vec![
            crate::analyze::AutopilotCycle { round: 1, score: 0, score_recorded: true, judge: "bridge/t".into(), ..Default::default() },
            crate::analyze::AutopilotCycle { round: 2, score: 0, score_recorded: true, judge: "bridge/t".into(), ..Default::default() },
        ];
        let trend = trend_summary(&cycles);
        assert!(trend.contains("score 0 -> 0 (stable)"), "{}", trend);
        assert!(!trend.contains("score not yet scored by a judge"), "{}", trend);
    }

    #[test]
    fn trend_declarations_show_partial_coverage() {
        let cycles = vec![
            crate::analyze::AutopilotCycle { round: 1, added: vec!["add".to_string()], added_recorded: true, ..Default::default() },
            crate::analyze::AutopilotCycle { round: 2, ..Default::default() },
        ];
        let trend = trend_summary(&cycles);
        assert!(trend.contains("2 waves"), "{}", trend);
        assert!(trend.contains("1 of 2 waves"), "{}", trend);
        assert!(!trend.contains("1 declarations, 1 distinct capabilities"), "{}", trend);
    }

    #[test]
    fn unlogged_cycle_declarations_are_not_published_as_zero() {
        let cycles = vec![crate::analyze::AutopilotCycle { round: 1, ..Default::default() }];
        let trend = trend_summary(&cycles);
        assert!(trend.contains("declarations not measured"), "{}", trend);
        assert!(!trend.contains("0 declarations"), "{}", trend);
    }

    #[test]
    fn unmeasured_success_delta_is_not_published_in_prose() {
        let mut before = arm("before", 1, 100);
        before.tag = "before".into();
        before.success_samples = 0;
        before.success_rate = 0.0;
        let mut after = arm("after", 1, 100);
        after.tag = "after".into();
        after.model = before.model.clone();
        after.success_rate = 1.0;
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        for text in [report.render_table(), report.render_article("t", &[])] {
            assert!(text.contains("success not measured"), "{}", text);
            assert!(!text.contains("success +1"), "{}", text);
            assert!(!text.contains("success -1"), "{}", text);
        }
    }

    #[test]
    fn comparison_json_marks_unmeasured_quality_deltas_as_null() {
        let mut before = arm("before", 1, 100);
        before.tag = "before".into();
        before.success_samples = 0;
        before.success_rate = 0.0;
        let mut after = arm("after", 1, 100);
        after.tag = "after".into();
        after.model = before.model.clone();
        after.success_rate = 1.0;
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        let json = report.to_json();
        assert!(json.contains("\"success_delta\":null"), "{}", json);
        assert!(!json.contains("\"success_delta\":1"), "{}", json);
    }

    #[test]
    fn comparison_json_does_not_publish_unmeasured_function_delta() {
        let mut before = arm("before", 1, 100);
        before.tag = "before".into();
        before.functions_final = 5;
        let mut after = arm("after", 1, 100);
        after.tag = "after".into();
        after.model = before.model.clone();
        after.functions_final = 0;
        after.functions_final_recorded = false;
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        let json = report.to_json();
        assert!(json.contains("\"function_delta\":null"), "{}", json);
        assert!(!json.contains("\"function_delta\":-5"), "{}", json);
    }

    #[test]
    fn comparison_json_marks_unmeasured_timing_endpoints_as_null() {
        let mut before = arm("before", 0, 0);
        before.tag = "before".into();
        let mut after = arm("after", 0, 0);
        after.tag = "after".into();
        after.model = before.model.clone();
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        let json = report.to_json();
        assert!(json.contains("\"before_ms\":null"), "{}", json);
        assert!(json.contains("\"after_ms\":null"), "{}", json);
    }


    #[test]
    fn comparison_json_publishes_no_fabricated_speed_ratio() {
        let mut before = arm("before", 0, 0);
        before.tag = "before".into();
        let mut after = arm("after", 1, 0);
        after.tag = "after".into();
        after.model = before.model.clone();
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        let json = report.to_json();
        assert!(json.contains("\"speed_ratio\":null"), "{}", json);
        assert!(!json.contains("\"speed_ratio\":1"), "{}", json);
    }

    #[test]
    fn unmeasured_legs_publish_no_speed_ratio() {
        let mut before = arm("before", 0, 0);
        before.tag = "before".into();
        let mut after = arm("after", 1, 0);
        after.tag = "after".into();
        after.model = before.model.clone();
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        for text in [report.render_table(), report.render_article("t", &[])] {
            assert!(text.contains("speed not measured"), "{}", text);
            assert!(!text.contains("(x1.00)"), "{}", text);
        }
    }

    #[test]
    fn arm_mean_ignores_unmeasured_round_times() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":100,"success":"true"}}"#.to_string(),
            r#"{"round":2,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":2,"kind":"round_end","model":"m","payload":{"success":"true"}}"#.to_string(),
        ];
        let report = summarize(&lines);
        assert_eq!(report.arms[0].mean_ms, 100, "unmeasured round diluted the mean");
        assert!(report.arms[0].mean_ms >= report.arms[0].min_ms);
        assert!(report.arms[0].mean_ms <= report.arms[0].max_ms);
    }

    #[test]
    fn arm_median_ignores_unmeasured_round_times() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c\",\"task_id\":\"t\",\"harness_rev\":\"0123456789abcdef:aaaaaaa:clean\"}}".to_string(),
            "{\"round\":1,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"total_ms\":100,\"success\":\"true\"}}".to_string(),
            "{\"round\":2,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c\",\"task_id\":\"t\",\"harness_rev\":\"0123456789abcdef:aaaaaaa:clean\"}}".to_string(),
            "{\"round\":2,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"success\":\"true\"}}".to_string(),
        ];
        let report = summarize(&lines);
        assert_eq!(report.arms[0].median_ms, 100, "{:?}", report.arms[0].median_ms);
    }

    #[test]
    fn arm_answer_rate_ignores_unrecorded_round_results() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":1,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"final_answer\":\"5\",\"total_ms\":100}}".to_string(),
            "{\"round\":2,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":2,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"total_ms\":100}}".to_string(),
        ];
        let report = summarize(&lines);
        assert!((report.arms[0].answer_rate - 1.0).abs() < 1e-9, "{:?}", report.arms[0].answer_rate);
    }

    #[test]
    fn arm_success_rate_ignores_unrecorded_round_results() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":1,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"success\":\"true\",\"total_ms\":100}}".to_string(),
            "{\"round\":2,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":2,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"total_ms\":100}}".to_string(),
        ];
        let report = summarize(&lines);
        assert!((report.arms[0].success_rate - 1.0).abs() < 1e-9, "{:?}", report.arms[0].success_rate);
    }

    #[test]
    fn summarize_cap_rate_counts_every_conversation_in_an_arm() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"A\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":1,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"success\":\"true\",\"final_answer\":\"5\"}}".to_string(),
            "{\"round\":2,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"B\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":2,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"success\":\"true\",\"final_answer\":\"5\"}}".to_string(),
            "{\"kind\":\"task_completed\",\"model\":\"m\",\"payload\":{\"conversation\":\"A\"}}".to_string(),
            "{\"kind\":\"task_incomplete\",\"model\":\"m\",\"payload\":{\"conversation\":\"B\"}}".to_string(),
        ];
        let report = summarize(&lines);
        assert_eq!(report.arms.len(), 1);
        assert!((report.arms[0].cap_rate - 0.5).abs() < 1e-9, "{:?}", report.arms[0].cap_rate);
    }

    #[test]
    fn summarize_reports_incomplete_rate_from_logged_task_incomplete() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"round_start\",\"model\":\"llama\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c1\",\"task_id\":\"t\"}}".to_string(),
            "{\"round\":1,\"kind\":\"round_end\",\"model\":\"llama\",\"payload\":{\"success\":\"true\",\"final_answer\":\"5\"}}".to_string(),
            "{\"round\":1,\"kind\":\"task_completed\",\"model\":\"llama\",\"payload\":{\"conversation\":\"c1\"}}".to_string(),
            "{\"round\":2,\"kind\":\"task_incomplete\",\"model\":\"llama\",\"payload\":{\"conversation\":\"c1\"}}".to_string(),
        ];
        let report = summarize(&lines);
        assert_eq!(report.arms.len(), 1);
        assert!((report.arms[0].incomplete_rate - 0.5).abs() < 1e-9, "{:?}", report.arms[0].incomplete_rate);
        assert!((report.arms[0].cap_rate - 0.5).abs() < 1e-9, "{:?}", report.arms[0].cap_rate);
    }

    #[test]
    fn dirty_revision_with_success_gain_is_not_adopt() {
        let mut before = arm("before", 0, 100);
        before.success_rate = 0.0;
        let mut after = arm("after", 1, 50);
        after.success_rate = 1.0;
        after.rev = "0123456789abcdef:bbbbbbb:dirty".to_string();
        let comparison = compare_arms(&before, &after);
        assert!(!comparison.revision_committed);
        assert_eq!(comparison.verdict, Verdict::Uncommitted);
        assert_ne!(comparison.verdict, Verdict::Adopt);
    }

    #[test]
    fn tied_medians_do_not_claim_a_slower_leg() {
        let comparison = compare_arms(&arm("before", 2, 100), &arm("after", 2, 100));
        assert_eq!(comparison.verdict, Verdict::Tradeoff);
        assert_eq!(comparison.speed_ratio, 1.0);
        assert!(!comparison.reason.contains("slower"), "{}", comparison.reason);
    }

    #[test]
    fn incomparable_verdict_schedules_remasure() {
        assert!(needs_remasure(Verdict::Incomparable));
    }

    #[test]
    fn zero_ms_baseline_is_not_an_infinite_speedup_or_adopt() {
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 100);
        before.median_ms = 50;
        after.median_ms = 0;
        let comparison = compare_arms(&before, &after);
        assert!(comparison.speed_ratio.is_finite(), "{:?}", comparison.speed_ratio);
        assert_ne!(comparison.verdict, Verdict::Adopt);
        let report = BenchmarkReport {
            arms: vec![before, after],
            analysis: Analysis::default(),
        };
        assert!(!report.to_json().contains(":inf"));
    }

    #[test]
    fn adopt_reason_credits_success_over_capability_gain() {
        let mut before = arm("before", 0, 100);
        before.success_rate = 0.0;
        let mut after = arm("after", 1, 100);
        after.success_rate = 1.0;
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.verdict, Verdict::Adopt);
        assert_eq!(comparison.reason, "success improved", "{}", comparison.reason);
    }

    #[test]
    fn success_gain_is_a_verdict_signal() {
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 100);
        before.success_rate = 0.5;
        after.success_rate = 1.0;
        let comparison = compare_arms(&before, &after);
        assert!(matches!(comparison.verdict, Verdict::Adopt), "{:?}", comparison.verdict);
        assert_eq!(comparison.reason, "success improved");
    }

    #[test]
    fn adherence_gain_is_a_verdict_signal() {
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 100);
        before.adherence_rate = 0.5;
        after.adherence_rate = 1.0;
        let comparison = compare_arms(&before, &after);
        assert!(matches!(comparison.verdict, Verdict::Adopt), "{:?}", comparison.verdict);
        assert!(comparison.adherence_delta > 0.49);
    }

    #[test]
    fn adherence_drop_is_rejected() {
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 100);
        before.adherence_rate = 1.0;
        after.adherence_rate = 0.5;
        let comparison = compare_arms(&before, &after);
        assert!(matches!(comparison.verdict, Verdict::Reject), "{:?}", comparison.verdict);
    }

    #[test]
    fn answer_rate_gain_is_a_verdict_signal() {
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 100);
        before.answer_rate = 0.5;
        after.answer_rate = 1.0;
        let comparison = compare_arms(&before, &after);
        assert!(matches!(comparison.verdict, Verdict::Adopt), "{:?}", comparison.verdict);
    }

    #[test]
    fn answer_rate_drop_is_rejected() {
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 100);
        before.answer_rate = 1.0;
        after.answer_rate = 0.5;
        let comparison = compare_arms(&before, &after);
        assert!(matches!(comparison.verdict, Verdict::Reject), "{:?}", comparison.verdict);
    }

    #[test]
    fn answer_rate_ignores_placeholder_final_answers() {
        let lines = vec![
            "{\"round\":1,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c\",\"task_id\":\"t\"}}".into(),
            "{\"round\":1,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"final_answer\":\"5\"}}".into(),
            "{\"round\":2,\"kind\":\"round_start\",\"model\":\"m\",\"payload\":{\"tag\":\"before\",\"conversation\":\"c\",\"task_id\":\"t\"}}".into(),
            "{\"round\":2,\"kind\":\"round_end\",\"model\":\"m\",\"payload\":{\"final_answer\":\"FINISHED\"}}".into(),
        ];
        let report = summarize(&lines);
        assert!((report.arms[0].answer_rate - 0.5).abs() < 1e-9, "{:?}", report.arms[0].answer_rate);
    }

    #[test]
    fn no_change_reason_does_not_call_a_quality_delta_caching() {
        let mut before = arm("before", 1, 100);
        before.success_rate = 1.0;
        let mut after = arm("after", 1, 200);
        after.rev = before.rev.clone();
        after.success_rate = 0.5;
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.verdict, Verdict::NoChange);
        assert!(!comparison.reason.contains("caching"), "{}", comparison.reason);
    }


    #[test]
    fn rate_cell_does_not_round_partial_credit_into_full_hits() {
        let cell = rate_cell(0.75, 2);
        assert!(cell.contains("75%"), "{}", cell);
        assert!(!cell.contains("(2/2)"), "{}", cell);
    }

    #[test]
    fn rate_cell_percentage_matches_its_fraction() {
        let cell = rate_cell(0.005, 100);
        assert!(cell.contains("0.5% (0.5/100)"), "{}", cell);
    }

    #[test]
    fn autonomous_session_table_marks_unrecorded_reason_as_not_measured() {
        let lines = vec![r#"{"round":1,"kind":"autopilot_cycle","payload":{"verdict":"revise","prompt_tokens":0,"added":[]}}"#.to_string()];
        let report = BenchmarkReport { arms: vec![], analysis: crate::analyze::analyze(&lines) };
        let row = report.render_article("t", &[]).lines().find(|line| line.starts_with("| 1 | revise")).unwrap_or("").to_string();
        assert_eq!(row.split('|').nth(3).unwrap_or("").trim(), "not measured", "{}", row);
        let recorded = vec![r#"{"round":1,"kind":"autopilot_cycle","payload":{"verdict":"revise","reason":"labelled result missing"}}"#.to_string()];
        let report = BenchmarkReport { arms: vec![], analysis: crate::analyze::analyze(&recorded) };
        let row = report.render_article("t", &[]).lines().find(|line| line.starts_with("| 1 | revise")).unwrap_or("").to_string();
        assert!(row.contains("labelled result missing"), "{}", row);
    }

    #[test]
    fn session_table_marks_unrecorded_added_as_not_measured() {
        let lines = vec![r#"{"round":1,"kind":"autopilot_cycle","payload":{"verdict":"revise"}}"#.to_string()];
        let report = BenchmarkReport { arms: vec![], analysis: crate::analyze::analyze(&lines) };
        let row = report.render_article("t", &[]).lines().find(|line| line.starts_with("| 1 | revise")).unwrap_or("").to_string();
        assert!(row.contains("not measured"), "{}", row);
        assert!(row.trim_end().ends_with("not measured |"), "{}", row);
    }

    #[test]
    fn recorded_zero_call_ms_and_keep_last_are_shown_in_session_table() {
        let lines = vec![r#"{"round":1,"kind":"autopilot_cycle","payload":{"verdict":"revise","call_ms":0,"keep_last":0,"added":["formatter"]}}"#.to_string()];
        let report = BenchmarkReport { arms: vec![], analysis: crate::analyze::analyze(&lines) };
        let row = report.render_article("t", &[]).lines().find(|line| line.starts_with("| 1 | revise")).unwrap_or("").to_string();
        assert!(row.contains("| 0 | 0 | formatter |"), "{}", row);
    }

    #[test]
    fn recorded_zero_prompt_tokens_are_shown_in_session_table() {
        let lines = vec![r#"{"round":1,"kind":"autopilot_cycle","payload":{"verdict":"revise","prompt_tokens":0,"completion_tokens":0,"call_ms":0,"keep_last":3,"added":["formatter"]}}"#.to_string()];
        let report = BenchmarkReport { arms: vec![], analysis: crate::analyze::analyze(&lines) };
        let row = report.render_article("t", &[]).lines().find(|line| line.starts_with("| 1 | revise")).unwrap_or("").to_string();
        assert!(row.contains("| 0 | 0 | 0 | 3 |"), "{}", row);
    }

    #[test]
    fn autonomous_session_table_marks_unrecorded_keep_last_as_not_measured() {
        let lines = vec![r#"{"round":1,"kind":"autopilot_cycle","payload":{"verdict":"revise","added":["formatter"]}}"#.to_string()];
        let report = BenchmarkReport { arms: vec![], analysis: crate::analyze::analyze(&lines) };
        let article = report.render_article("t", &[]);
        let row = article.lines().find(|line| line.starts_with("| 1 | revise")).unwrap_or("");
        assert!(row.matches("not measured").count() >= 4, "{:?}", row);
    }

    #[test]
    fn autonomous_session_table_marks_unmeasured_counts_as_not_measured() {
        let lines = vec![r#"{"round":1,"kind":"autopilot_cycle","payload":{"verdict":"revise","added":["formatter"]}}"#.to_string()];
        let report = BenchmarkReport { arms: vec![], analysis: crate::analyze::analyze(&lines) };
        let article = report.render_article("t", &[]);
        let row = article.lines().find(|line| line.starts_with("| 1 | revise")).unwrap_or("");
        assert!(row.contains("not measured"), "{:?}", row);
        assert!(!row.contains("| 0 | 0 | 0 |"), "{:?}", row);
    }

    #[test]
    fn article_marks_unrecorded_test_duration_as_not_measured() {
        let lines = vec![r#"{"round":1,"kind":"autopilot_test","payload":{"test_file":"tests/x.rs","passed":"true","capability_verified":"true"}}"#.to_string()];
        let report = BenchmarkReport { arms: vec![], analysis: crate::analyze::analyze(&lines) };
        let article = report.render_article("t", &[]);
        let row = article.lines().find(|line| line.starts_with("| 1 | tests/x.rs")).unwrap_or("");
        assert!(row.contains("not measured"), "{:?}", row);
        assert!(!row.ends_with("| 0 |"), "{:?}", row);
    }

    #[test]
    fn article_marks_unrecorded_test_pass_as_not_measured() {
        let lines = vec![r#"{"round":1,"kind":"autopilot_test","payload":{}}"#.to_string()];
        let analysis = crate::analyze::analyze(&lines);
        let report = BenchmarkReport { arms: vec![], analysis };
        let article = report.render_article("t", &[]);
        assert!(article.contains("not measured"), "{}", article);
    }

    #[test]
    fn article_marks_unrecorded_capability_verification_as_not_measured() {
        let lines = vec![r#"{"round":1,"kind":"autopilot_test","payload":{"passed":"true"}}"#.to_string()];
        let analysis = crate::analyze::analyze(&lines);
        let report = BenchmarkReport { arms: vec![], analysis };
        let article = report.render_article("t", &[]);
        assert!(article.contains("not measured"), "{}", article);
    }

    #[test]
    fn missing_timing_in_one_leg_is_insufficient_data() {
        let before = arm("before", 0, 0);
        let after = arm("after", 0, 50);
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.verdict, Verdict::InsufficientData, "{:?}", comparison);
        assert!(comparison.reason.contains("no timing data"), "{}", comparison.reason);
    }

    #[test]
    fn missing_timing_in_both_legs_is_insufficient_data() {
        let mut before = arm("before", 1, 0);
        before.tag = "before".into();
        let mut after = arm("after", 1, 0);
        after.tag = "after".into();
        after.model = before.model.clone();
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.verdict, Verdict::InsufficientData, "{:?}", comparison);
        assert!(comparison.reason.contains("no timing data"), "{}", comparison.reason);
        assert!(needs_remasure(comparison.verdict));
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        assert!(report.render_article("t", &[]).contains("no timing data"));
    }

    #[test]
    fn arm_adherence_ignores_rounds_without_a_logged_probe() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":1,"kind":"needs_declared","model":"m","payload":{"raw_probe":"NEED|add|fn()|1|sum","names":["add"]}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"total_ms":100}}"#.to_string(),
            r#"{"round":2,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t"}}"#.to_string(),
            r#"{"round":2,"kind":"round_end","model":"m","payload":{"total_ms":100}}"#.to_string(),
        ];
        let report = summarize(&lines);
        assert!((report.arms[0].adherence_rate - 1.0).abs() < 1e-9, "{:?}", report.arms[0].adherence_rate);
    }

    #[test]
    fn functions_final_ignores_trailing_unmeasured_round() {
        let lines = vec![
            r#"{"round":1,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t","harness_rev":"0123456789abcdef:aaaaaaa:clean"}}"#.to_string(),
            r#"{"round":1,"kind":"round_end","model":"m","payload":{"functions_after":2,"total_ms":100}}"#.to_string(),
            r#"{"round":2,"kind":"round_start","model":"m","payload":{"tag":"before","conversation":"c","task_id":"t","harness_rev":"0123456789abcdef:aaaaaaa:clean"}}"#.to_string(),
        ];
        let report = summarize(&lines);
        assert_eq!(report.arms[0].functions_final, 2, "{:?}", report.arms[0].functions_final);
    }

    #[test]
    fn article_publishes_judge_verdict_and_score_reasons() {
        let lines = vec![r#"{"round":1,"kind":"ai_analysis","payload":{"verdict":"revise","verdict_reason":"answer echoed the task","score":5,"reason":"arithmetic wrong","evidence":["task_step.raw"]}}"#.to_string()];
        let report = BenchmarkReport { arms: vec![], analysis: crate::analyze::analyze(&lines) };
        let article = report.render_article("t", &[]);
        assert!(article.contains("answer echoed the task"), "{}", article);
        assert!(article.contains("arithmetic wrong"), "{}", article);
    }

    #[test]
    fn unrecorded_context_pct_is_not_published_as_zero() {
        let mut a = arm("m", 1, 100);
        a.tag = "before".into();
        a.context_pct_recorded = false;
        a.probe_ms_recorded = true;
        a.evolve_ms_recorded = true;
        a.answer_ms_recorded = true;
        a.call_ms_recorded = true;
        a.prompt_tokens = 10;
        a.completion_tokens = 5;
        a.avg_probe_ms = 1;
        a.avg_evolve_ms = 1;
        a.avg_answer_ms = 1;
        a.avg_call_ms = 1;
        let report = BenchmarkReport { arms: vec![a], analysis: crate::analyze::analyze(&[]) };
        let row = report.render_table().lines().find(|line| line.starts_with("m ")).unwrap_or("").to_string();
        assert_eq!(row.matches("not measured").count(), 1, "{}", row);
    }



    #[test]
    fn benchmark_table_marks_unrecorded_token_counts_as_not_measured() {
        let mut a = arm("a", 1, 100);
        a.tokens_recorded = false;
        let empty = BenchmarkReport { arms: vec![a.clone()], analysis: crate::analyze::analyze(&[]) };
        let empty_row = empty.render_table().lines().find(|line| line.trim_start().starts_with("a ")).unwrap_or("").to_string();
        a.prompt_tokens = 12;
        a.completion_tokens = 34;
        a.tokens_recorded = true;
        let measured = BenchmarkReport { arms: vec![a], analysis: crate::analyze::analyze(&[]) };
        let measured_row = measured.render_table().lines().find(|line| line.trim_start().starts_with("a ")).unwrap_or("").to_string();
        assert!(measured_row.contains("12") && measured_row.contains("34"), "{}", measured_row);
        assert_eq!(empty_row.matches("not measured").count(), measured_row.matches("not measured").count() + 2, "{}", empty_row);
    }

    #[test]
    fn rendered_verdict_reason_is_not_duplicated() {
        let mut before = arm("before", 1, 100);
        before.rounds = 1;
        before.tag = "before".into();
        let mut after = arm("after", 1, 100);
        after.tag = "after".into();
        after.model = before.model.clone();
        after.rounds = 1;
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        let article = report.render_article("t", &[]);
        assert_eq!(article.matches("fewer than two rounds in a leg").count(), 1, "{}", article);
    }

    #[test]
    fn recorded_zero_token_counts_are_shown_in_benchmark_table() {
        let mut a = arm("a", 1, 100);
        a.tokens_recorded = true;
        a.probe_ms_recorded = true;
        a.evolve_ms_recorded = true;
        a.answer_ms_recorded = true;
        a.call_ms_recorded = true;
        a.avg_probe_ms = 1;
        a.avg_evolve_ms = 1;
        a.avg_answer_ms = 1;
        a.avg_call_ms = 1;
        let report = BenchmarkReport { arms: vec![a], analysis: crate::analyze::analyze(&[]) };
        let row = report.render_table().lines().find(|line| line.trim_start().starts_with("a ")).unwrap_or("").to_string();
        assert!(!row.contains("not measured"), "{}", row);
    }

    #[test]
    fn benchmark_table_marks_unmeasured_phase_averages_as_not_measured() {
        let report = BenchmarkReport { arms: vec![arm("a", 1, 100)], analysis: crate::analyze::analyze(&[]) };
        let table = report.render_table();
        let row = table.lines().find(|line| line.trim_start().starts_with("a ")).unwrap_or("");
        assert!(row.contains("not measured"), "{:?}", row);
        assert!(!row.contains("0/0/0 ms"), "{:?}", row);
    }

    #[test]
    fn benchmark_table_marks_unmeasured_rates_as_not_measured() {
        let mut a = arm("a", 1, 100);
        a.success_samples = 0;
        a.echo_samples = 0;
        a.tool_call_samples = 0;
        a.answer_samples = 0;
        a.adherence_samples = 0;
        a.cap_samples = 0;
        let report = BenchmarkReport { arms: vec![a], analysis: crate::analyze::analyze(&[]) };
        let table = report.render_table();
        let row = table.lines().find(|line| line.trim_start().starts_with("a ")).unwrap_or("");
        assert!(row.contains("not measured"), "{:?}", row);
        assert!(!row.contains("0%"), "{:?}", row);
    }

    #[test]
    fn benchmark_table_does_not_publish_unmeasured_timing_as_zero_ms() {
        let report = BenchmarkReport { arms: vec![arm("a", 1, 0)], analysis: crate::analyze::analyze(&[]) };
        let table = report.render_table();
        assert!(table.contains("not measured"), "{}", table);
        assert!(!table.contains("0       0       0       0"), "{}", table);
    }

    #[test]
    fn results_table_does_not_publish_unmeasured_timing_as_zero_ms() {
        let report = BenchmarkReport { arms: vec![arm("a", 1, 0)], analysis: crate::analyze::analyze(&[]) };
        let article = report.render_article("t", &[]);
        let row = article.lines().find(|line| line.starts_with("| a (")).unwrap_or("");
        assert!(row.contains("not measured"), "{:?}", row);
        assert!(!row.contains("| 0 | 0 | 0 | 0 |"), "{:?}", row);
    }

    #[test]
    fn docked_models_with_no_timing_are_not_published_as_zero_ms() {
        let unmeasured = arm("a", 1, 0);
        let measured = arm("b", 1, 100);
        let report = BenchmarkReport { arms: vec![unmeasured, measured], analysis: crate::analyze::analyze(&[]) };
        let article = report.render_article("t", &[]);
        let docked = article.split("## Docked models").nth(1).unwrap_or("");
        let row = docked.lines().find(|line| line.starts_with("| a |")).unwrap_or("");
        assert!(row.contains("not measured"), "{:?}", row);
    }

    #[test]
    fn docked_models_median_ignores_unmeasured_arms() {
        let unmeasured = arm("a", 1, 0);
        let mut measured = arm("a", 1, 100);
        measured.tag = "after".into();
        let other = arm("b", 1, 50);
        let report = BenchmarkReport { arms: vec![unmeasured, measured, other], analysis: crate::analyze::analyze(&[]) };
        let article = report.render_article("t", &[]);
        let docked = article.split("## Docked models").nth(1).unwrap_or("");
        let row = docked.lines().find(|line| line.starts_with("| a |")).unwrap_or("");
        assert!(row.contains("| 100 |"), "{:?}", row);
        assert!(!row.contains("| 50 |"), "{:?}", row);
    }

    #[test]
    fn docked_models_median_column_is_a_median() {
        let first = arm("a", 1, 100);
        let mut second = arm("a", 1, 200);
        second.tag = "after".into();
        let other = arm("b", 1, 100);
        let report = BenchmarkReport { arms: vec![first, second, other], analysis: crate::analyze::analyze(&[]) };
        let article = report.render_article("t", &[]);
        assert!(article.contains("| 150 |"), "{}", article);
    }

    #[test]
    fn comparison_json_names_inventory_delta_honestly() {
        let mut before = arm("before", 2, 100);
        before.tag = "before".into();
        let mut after = arm("after", 1, 100);
        after.tag = "after".into();
        after.model = before.model.clone();
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        let json = report.to_json();
        assert!(json.contains("\"function_delta\":-1"), "{}", json);
        assert!(!json.contains("\"functions_added\":-1"), "{}", json);
    }

    #[test]
    fn comparison_json_publishes_revert_and_gate_fields() {
        let mut before = arm("before", 1, 100);
        before.tag = "before".into();
        let mut after = arm("after", 2, 200);
        after.tag = "after".into();
        after.model = before.model.clone();
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        let json = report.to_json();
        assert!(json.contains("\"same_rev\":false"), "{}", json);
        assert!(json.contains("\"revision_committed\":true"), "{}", json);
        assert!(json.contains("\"revert_capability_delta\":"), "{}", json);
        assert!(json.contains("\"revert_speed_ratio\":"), "{}", json);
    }

    #[test]
    fn cap_rate_delta_is_published_in_comparison_json() {
        let mut before = arm("before", 1, 100);
        before.tag = "before".into();
        let mut after = arm("after", 1, 100);
        after.tag = "after".into();
        after.model = before.model.clone();
        after.cap_rate = 0.5;
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        assert!(report.to_json().contains("\"cap_rate_delta\":0.5"), "{}", report.to_json());
    }

    #[test]
    fn same_revision_capability_loss_is_not_called_caching() {
        let mut before = arm("before", 2, 100);
        before.tag = "before".into();
        let mut after = arm("after", 1, 100);
        after.tag = "after".into();
        after.model = before.model.clone();
        after.rev = before.rev.clone();
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.verdict, Verdict::NoChange);
        assert!(!comparison.reason.contains("caching"), "{}", comparison.reason);
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        let table = report.render_table();
        let article = report.render_article("t", &[]);
        assert!(table.contains("quality difference not attributable"), "{}", table);
        assert!(article.contains("quality difference not attributable"), "{}", article);
        assert!(!article.contains("caching"), "{}", article);
    }

    #[test]
    fn same_revision_cap_rate_rise_is_not_called_caching() {
        let mut before = arm("before", 1, 100);
        before.tag = "before".into();
        let mut after = arm("after", 1, 100);
        after.tag = "after".into();
        after.model = before.model.clone();
        after.rev = before.rev.clone();
        after.cap_rate = 0.5;
        let report = BenchmarkReport { arms: vec![before, after], analysis: crate::analyze::analyze(&[]) };
        let table = report.render_table();
        let article = report.render_article("test", &["t".to_string()]);
        assert!(table.contains("quality difference not attributable"), "{}", table);
        assert!(article.contains("quality difference not attributable"), "{}", article);
        assert!(!table.contains("caching"), "{}", table);
        assert!(!article.contains("caching"), "{}", article);
    }

    #[test]
    fn cap_rate_drop_is_a_verdict_signal() {
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 100);
        before.cap_rate = 0.5;
        after.cap_rate = 0.0;
        let comparison = compare_arms(&before, &after);
        assert!(matches!(comparison.verdict, Verdict::Adopt), "{:?}", comparison.verdict);
        assert_eq!(comparison.reason, "long-task cap hit rate fell");
    }

    #[test]
    fn unmeasured_cap_rate_does_not_fabricate_an_adoption() {
        let mut before = arm("before", 1, 100);
        before.cap_rate = 0.5;
        let mut after = arm("after", 1, 100);
        after.cap_rate = 0.0;
        after.cap_samples = 0;
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.cap_rate_delta, 0.0, "{:?}", comparison.cap_rate_delta);
        assert!(!matches!(comparison.verdict, Verdict::Adopt), "{:?}", comparison.verdict);
    }

    #[test]
    fn unmeasured_final_inventory_cannot_certify_a_capability_gain() {
        let mut before = arm("before", 0, 100);
        before.tag = "before".into();
        before.functions_final_recorded = false;
        let mut after = arm("after", 1, 100);
        after.tag = "after".into();
        after.model = before.model.clone();
        after.functions_final_recorded = true;
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.verdict, Verdict::InsufficientData, "{:?}", comparison);
        assert!(comparison.reason.contains("not measured"), "{}", comparison.reason);
    }

    #[test]
    fn blank_task_set_does_not_certify_a_verdict() {
        let mut before = arm("before", 1, 100);
        before.tag = "before".into();
        before.tasks = vec![String::new()];
        let mut after = arm("after", 1, 100);
        after.tag = "after".into();
        after.model = before.model.clone();
        after.tasks = vec![String::new()];
        let comparison = compare_arms(&before, &after);
        assert!(!comparison.same_tasks);
        assert_eq!(comparison.verdict, Verdict::Incomparable, "{:?}", comparison);
        assert!(comparison.reason.contains("task set not recorded"), "{}", comparison.reason);
    }

    #[test]
    fn unmeasured_success_rate_does_not_fabricate_a_rejection() {
        let mut before = arm("before", 1, 100);
        before.success_rate = 1.0;
        let mut after = arm("after", 1, 100);
        after.success_rate = 0.0;
        after.success_samples = 0;
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.verdict, Verdict::InsufficientData, "{:?}", comparison);
        assert!(comparison.reason.contains("not measured"), "{}", comparison.reason);
    }

    #[test]
    fn capability_loss_is_rejected_despite_success_gain() {
        let mut before = arm("before", 2, 100);
        before.success_rate = 0.5;
        let mut after = arm("after", 1, 100);
        after.success_rate = 1.0;
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.function_delta, -1);
        assert_eq!(comparison.verdict, Verdict::Reject, "{:?}", comparison);
        assert_eq!(comparison.reason, "capability lost");
    }

    #[test]
    fn cap_hit_rise_is_rejected_despite_success_gain() {
        let mut before = arm("before", 1, 100);
        before.success_rate = 0.0;
        let mut after = arm("after", 2, 100);
        after.success_rate = 1.0;
        after.cap_rate = 0.5;
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.verdict, Verdict::Reject);
        assert!(comparison.reason.contains("cap hit rate rose"), "{}", comparison.reason);
    }

    #[test]
    fn tool_call_gain_is_a_verdict_signal() {
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 100);
        before.tool_call_success_rate = 0.5;
        after.tool_call_success_rate = 1.0;
        let c = compare_arms(&before, &after);
        assert_eq!(c.tool_call_delta, 0.5);
        assert_eq!(c.verdict, Verdict::Adopt);
        assert_eq!(c.reason, "tool calls improved");
    }

    #[test]
    fn echo_drop_is_a_verdict_signal() {
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 100);
        before.echo_rate = 0.5;
        after.echo_rate = 0.0;
        let c = compare_arms(&before, &after);
        assert_eq!(c.echo_delta, -0.5);
        assert_eq!(c.verdict, Verdict::Adopt);
        assert_eq!(c.reason, "echo rate fell");
    }

    #[test]
    fn answer_gain_survives_unstable_timing() {
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 100);
        before.answer_rate = 0.5;
        after.answer_rate = 1.0;
        after.max_ms = 400;
        after.min_ms = 100;
        let comparison = compare_arms(&before, &after);
        assert!(matches!(comparison.verdict, Verdict::Adopt), "{:?}", comparison.verdict);
    }

    #[test]
    fn trend_summary_reports_direction() {
        use crate::analyze::AutopilotCycle;
        let base = AutopilotCycle {
            judge: "bridge/test".into(),
            score: 5,
            score_recorded: true,
            prompt_tokens: 100,
            prompt_tokens_recorded: true,
            added: vec!["add".into()],
            added_recorded: true,
            ..Default::default()
        };
        let mut better = base.clone();
        better.score = 8;
        better.prompt_tokens = 80;
        let summary = trend_summary(&[base, better]);
        assert!(summary.contains("2 waves"));
        assert!(summary.contains("improving"));
        assert!(summary.contains("2 declarations, 1 distinct"));
    }

    #[test]
    fn trend_summary_excludes_hash_stub_capabilities() {
        use crate::analyze::AutopilotCycle;
        let cycles: Vec<_> = ["cap_dee2dc", "add"]
            .iter()
            .map(|name| AutopilotCycle {
                score: 5,
            score_recorded: true,
                added: vec![name.to_string()],
            added_recorded: true,
                ..Default::default()
            })
            .collect();
        let summary = trend_summary(&cycles);
        assert!(summary.contains("2 declarations, 1 distinct"), "{}", summary);
    }

    #[test]
    fn trend_summary_counts_distinct_capabilities() {
        use crate::analyze::AutopilotCycle;
        let cycles: Vec<_> = ["formatter", "formatter", "formatter", "add"]
            .iter()
            .map(|name| AutopilotCycle {
                added: vec![name.to_string()],
            added_recorded: true,
                ..Default::default()
            })
            .collect();
        let summary = trend_summary(&cycles);
        assert!(summary.contains("4 declarations, 2 distinct"), "{}", summary);
        assert!(!summary.contains("capabilities added: 4"));
    }

    #[test]
    fn trend_summary_ignores_unscored_waves() {
        use crate::analyze::AutopilotCycle;
        let cycles: Vec<_> = [0, 0, 5, 8]
            .iter()
            .map(|score| AutopilotCycle {
                score: *score,
                score_recorded: *score > 0,
                judge: "bridge/test".into(),
                ..Default::default()
            })
            .collect();
        let summary = trend_summary(&cycles);
        assert!(summary.contains("score 5 -> 8 (improving)"), "{}", summary);
        assert!(!summary.contains("score 0 -> 8"), "{}", summary);
    }

    #[test]
    fn trend_summary_reports_a_single_score() {
        use crate::analyze::AutopilotCycle;
        let summary = trend_summary(&[AutopilotCycle {
            score: 6,
            score_recorded: true,
            ..Default::default()
        }]);
        assert!(summary.contains("score 6 (only one scored wave)"), "{}", summary);
    }

    #[test]
    fn trend_summary_reports_uncomparable_judges_when_judges_are_mixed() {
        use crate::analyze::AutopilotCycle;
        let cycles = vec![
            AutopilotCycle { score_recorded: true, score: 5, judge: "self/llama".into(), ..Default::default() },
            AutopilotCycle { score_recorded: true, score: 8, judge: "bridge/llama".into(), ..Default::default() },
        ];
        let summary = trend_summary(&cycles);
        assert!(summary.contains("score 5 -> 8 (uncomparable judges)"), "{}", summary);
        assert!(!summary.contains("improving"), "{}", summary);
    }

    #[test]
    fn trend_summary_keeps_direction_for_one_judge() {
        use crate::analyze::AutopilotCycle;
        let cycles = vec![
            AutopilotCycle { score_recorded: true, score: 5, judge: "bridge/llama".into(), ..Default::default() },
            AutopilotCycle { score_recorded: true, score: 8, judge: "bridge/llama".into(), ..Default::default() },
        ];
        let summary = trend_summary(&cycles);
        assert!(summary.contains("score 5 -> 8 (improving)"), "{}", summary);
    }

    #[test]
    fn trend_summary_does_not_claim_token_direction_when_a_judge_is_unknown() {
        use crate::analyze::AutopilotCycle;
        let cycles = vec![
            AutopilotCycle { prompt_tokens_recorded: true, score_recorded: true, score: 5, judge: "bridge/llama".into(), prompt_tokens: 830, ..Default::default() },
            AutopilotCycle { prompt_tokens_recorded: true, score_recorded: true, score: 8, judge: "".into(), prompt_tokens: 380, ..Default::default() },
        ];
        let summary = trend_summary(&cycles);
        assert!(summary.contains("tokens 830 -> 380 (uncomparable judges)"), "{}", summary);
        assert!(!summary.contains("shrinking"), "{}", summary);
    }

    #[test]
    fn trend_summary_does_not_claim_token_direction_across_mixed_judges() {
        use crate::analyze::AutopilotCycle;
        let cycles = vec![
            AutopilotCycle { prompt_tokens_recorded: true, score_recorded: true, score: 5, judge: "self/llama".into(), prompt_tokens: 830, ..Default::default() },
            AutopilotCycle { prompt_tokens_recorded: true, score_recorded: true, score: 8, judge: "bridge/llama".into(), prompt_tokens: 380, ..Default::default() },
        ];
        let summary = trend_summary(&cycles);
        assert!(summary.contains("tokens 830 -> 380 (uncomparable judges)"), "{}", summary);
        assert!(!summary.contains("shrinking"), "{}", summary);
    }

    #[test]
    fn trend_summary_ignores_unmeasured_token_waves() {
        use crate::analyze::AutopilotCycle;
        let cycles: Vec<_> = [100, 250, 0]
            .iter()
            .map(|&prompt_tokens| AutopilotCycle {
                judge: "bridge/test".into(),
                prompt_tokens,
                prompt_tokens_recorded: prompt_tokens > 0,
                ..Default::default()
            })
            .collect();
        let summary = trend_summary(&cycles);
        assert!(summary.contains("growing (+150)"), "{}", summary);
        assert!(!summary.contains("shrinking"), "{}", summary);
        assert!(summary.contains("3 waves"), "{}", summary);
    }

    #[test]
    fn trend_summary_reports_token_direction() {
        use crate::analyze::AutopilotCycle;
        let cycles = vec![
            AutopilotCycle {
            judge: "bridge/test".into(),
                prompt_tokens: 100,
            prompt_tokens_recorded: true,
                ..Default::default()
            },
            AutopilotCycle {
            judge: "bridge/test".into(),
                prompt_tokens: 250,
            prompt_tokens_recorded: true,
                ..Default::default()
            },
        ];
        let summary = trend_summary(&cycles);
        assert!(summary.contains("growing (+150)"), "{}", summary);
    }

    #[test]
    fn refused_verdicts_schedule_remasure() {
        assert!(needs_remasure(Verdict::Unstable));
        assert!(needs_remasure(Verdict::InsufficientData));
        assert!(needs_remasure(Verdict::NoChange));
        assert!(needs_remasure(Verdict::Uncommitted));
        assert!(!needs_remasure(Verdict::Adopt));
        assert!(!needs_remasure(Verdict::Reject));
        assert!(!needs_remasure(Verdict::Tradeoff));
    }

    #[test]
    fn advisory_match_rate_uses_the_compared_denominator() {
        let mut analysis = Analysis::default();
        analysis.ground_truth_judged = 20;
        analysis.judge_truth_matches = 5;
        analysis.judge_agreements = 5;
        analysis.judge_false_accepts = 3;
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Judge", &[]);
        assert!(
            article.contains("matched ground truth 5 of 8 compared"),
            "{}",
            article
        );
        assert!(
            article.contains("second judge matched: 5 (62% of 8 compared)"),
            "{}",
            article
        );
    }

    #[test]
    fn article_reports_task_filled_arguments() {
        let mut analysis = Analysis::default();
        analysis.tool_calls = 4;
        analysis.tool_completions = 2;
        analysis.tool_filled = 1;
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Tools", &[]);
        assert!(
            article.contains("0 unusable, 1 task-filled"),
            "{}",
            article
        );
    }

    #[test]
    fn article_reports_tool_assisted_completions() {
        let mut analysis = Analysis::default();
        analysis.tool_calls = 5;
        analysis.tool_call_failures = 1;
        analysis.tool_completions = 3;
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Tools", &[]);
        assert!(
            article.contains("tool-assisted completions: 3 (5 calls, 1 unusable, 0 task-filled)"),
            "{}",
            article
        );
    }

    #[test]
    fn article_reconciles_the_second_judge_denominator() {
        let mut analysis = Analysis::default();
        analysis.ground_truth_judged = 20;
        analysis.judge_truth_matches = 5;
        analysis.judge_agreements = 5;
        analysis.judge_disagreements = 1;
        analysis.judge_false_accepts = 3;
        analysis.judge_false_rejects = 1;
        analysis.judge_unparsed = 2;
        analysis.judge_unparsed = 2;
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Judge", &[]);
        assert!(
            article.contains("second judge compared 12 verdicts"),
            "{}",
            article
        );
        assert!(article.contains("5 agreements"), "{}", article);
    }

    #[test]
    fn benchmark_json_carries_the_analysis_section() {
        let mut analysis = Analysis::default();
        analysis.ground_truth_judged = 7;
        analysis.judge_truth_matches = 2;
        analysis.judge_false_accepts = 4;
        analysis.judge_false_rejects = 1;
        analysis.judge_unparsed = 2;
        analysis.model_completions = 5;
        analysis.assisted_completions = 3;
        analysis.worker_correct = 2;
        analysis.worker_wrong = 1;
        analysis.worker_by_task.insert("sum-pair".into(), (2, 1));
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let json = report.to_json();
        assert!(json.contains("\"analysis\":{"), "{}", json);
        assert!(json.contains("\"ground_truth_judged\":7"), "{}", json);
        assert!(json.contains("\"judge_truth_matches\":2"), "{}", json);
        assert!(json.contains("\"judge_false_accepts\":4"), "{}", json);
        assert!(json.contains("\"judge_false_rejects\":1"), "{}", json);
        assert!(json.contains("\"judge_unparsed\":2"), "{}", json);
        assert!(json.contains("\"model_completions\":5"), "{}", json);
        assert!(json.contains("\"assisted_completions\":3"), "{}", json);
        assert!(json.contains("\"worker_correct\":2"), "{}", json);
        assert!(json.contains("\"worker_wrong\":1"), "{}", json);
        assert!(
            json.contains("\"worker_by_task\":{\"sum-pair\":[2,1]}"),
            "{}",
            json
        );
    }

    #[test]
    fn article_reports_second_judge_false_accepts_and_false_rejects() {
        let mut analysis = Analysis::default();
        analysis.ground_truth_judged = 6;
        analysis.judge_truth_matches = 2;
        analysis.judge_false_accepts = 3;
        analysis.judge_false_rejects = 1;
        analysis.judge_unparsed = 2;
        analysis.judge_unparsed = 2;
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Judge", &[]);
        assert!(
            article.contains(
                "second judge: false accepts: 3; false rejects: 1; unparsed: 2"
            ),
            "{}",
            article
        );
    }

    #[test]
    fn article_states_how_many_tasks_have_no_unassisted_answer() {
        let mut analysis = Analysis::default();
        analysis.completion_by_task.insert("sum-pair".into(), (3, 0));
        analysis.completion_by_task.insert("clamp-value".into(), (0, 4));
        analysis.completion_by_task.insert("double-list".into(), (0, 5));
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Coverage", &[]);
        assert!(
            article.contains("tasks with no unassisted worker answer: 2 of 3"),
            "{}",
            article
        );
    }

    #[test]
    fn article_splits_worker_success_per_task() {
        let mut analysis = Analysis::default();
        analysis.worker_by_task.insert("is-palindrome".into(), (3, 0));
        analysis.worker_by_task.insert("max-of-two".into(), (0, 2));
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Workers", &[]);
        assert!(
            article.contains("| Task | Worker answers | Correct | Success |"),
            "{}",
            article
        );
        assert!(article.contains("| is-palindrome | 3 | 3 | 100% |"), "{}", article);
        assert!(article.contains("| max-of-two | 2 | 0 | 0% |"), "{}", article);
    }

    #[test]
    fn article_splits_completions_per_task() {
        let mut analysis = Analysis::default();
        analysis.completion_by_task.insert("is-palindrome".into(), (3, 0));
        analysis.completion_by_task.insert("double-list".into(), (0, 3));
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Completions", &[]);
        assert!(
            article.contains("| Task | Model completions | Harness-assisted |"),
            "{}",
            article
        );
        assert!(article.contains("| is-palindrome | 3 | 0 |"), "{}", article);
        assert!(article.contains("| double-list | 0 | 3 |"), "{}", article);
    }

    #[test]
    fn article_separates_worker_capability_from_harness_assistance() {
        let mut analysis = Analysis::default();
        analysis.model_completions = 3;
        analysis.assisted_completions = 7;
        analysis.worker_correct = 1;
        analysis.worker_wrong = 2;
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Workers", &[]);
        assert!(article.contains("## Worker capability"), "{}", article);
        assert!(
            article.contains("model completions: 3; harness-assisted completions: 7"),
            "{}",
            article
        );
        assert!(
            article.contains("worker answers against ground truth: 1 correct, 2 wrong"),
            "{}",
            article
        );
        assert!(article.contains("worker success rate: 33% (1/3)"), "{}", article);
    }

    #[test]
    fn article_states_ground_truth_is_trusted_and_model_judge_advisory() {
        let mut analysis = Analysis::default();
        analysis.ground_truth_judged = 34;
        analysis.judge_truth_matches = 5;
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Judges", &[]);
        assert!(
            article.contains("deterministic verifier is the trusted correctness judge"),
            "{}",
            article
        );
        assert!(
            article.contains("model second judge is advisory"),
            "{}",
            article
        );
        assert!(article.contains("matched ground truth 5 of 34 (15%)"), "{}", article);
    }

    #[test]
    fn article_publishes_per_task_ground_truth_table() {
        let mut analysis = Analysis::default();
        analysis.ground_truth_by_task.insert("is-palindrome".into(), (5, 5));
        analysis.ground_truth_by_task.insert("double-list".into(), (5, 0));
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Truth", &[]);
        assert!(article.contains("| Task | Ground-truth verdicts | Second judge matched |"), "{}", article);
        assert!(article.contains("| is-palindrome | 5 | 5 (100%) |"), "{}", article);
        assert!(article.contains("| double-list | 5 | 0 (0%) |"), "{}", article);
    }

    #[test]
    fn article_publishes_ground_truth_match_rate() {
        let mut analysis = Analysis::default();
        analysis.ground_truth_judged = 4;
        analysis.judge_truth_matches = 1;
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Truth", &[]);
        assert!(article.contains("## Ground truth"), "{}", article);
        assert!(article.contains("ground-truth verdicts: 4"), "{}", article);
        assert!(article.contains("second judge matched: 1 (25% of 4)"), "{}", article);
    }

    #[test]
    fn article_publishes_judge_agreement_rate() {
        let mut analysis = Analysis::default();
        analysis.judge_agreements = 3;
        analysis.judge_disagreements = 1;
        analysis.judge_unparsed = 2;
        analysis.judge_false_accepts = 1;
        let report = BenchmarkReport {
            arms: vec![],
            analysis,
        };
        let article = report.render_article("Judges", &[]);
        assert!(article.contains("## Judge agreement"), "{}", article);
        assert!(article.contains("3 agree, 2 disagree (1 false accepts)"), "{}", article);
        assert!(article.contains("60% (3/5)"), "{}", article);
        assert!(article.contains("unparsed: 2"), "{}", article);
    }

    #[test]
    fn variance_section_reports_iqr_for_repeated_rounds() {
        let mut repeated = arm("after", 1, 30);
        repeated.durations = vec![10, 20, 30, 40, 50];
        repeated.min_ms = 10;
        repeated.max_ms = 50;
        repeated.timing_samples = 5;
        let report = BenchmarkReport {
            arms: vec![repeated],
            analysis: Analysis::default(),
        };
        let article = report.render_article("Variance", &["t".into()]);
        assert!(article.contains("## Variance"), "{}", article);
        assert!(article.contains("| 5 | 20 | 10 | 30 | 50 |"), "{}", article);
        let mut one_shot = arm("before", 1, 10);
        one_shot.durations = vec![10];
        one_shot.timing_samples = 1;
        let single = BenchmarkReport {
            arms: vec![one_shot],
            analysis: Analysis::default(),
        };
        let article = single.render_article("Variance", &["t".into()]);
        assert!(article.contains("n=1"), "{}", article);
    }

    #[test]
    fn repeated_trials_aggregate_durations_per_trial() {
        let mut first = RoundAnalysis::default();
        first.trial = "t-1".into();
        first.total_ms = 10;
        first.total_ms_recorded = true;
        let mut second = RoundAnalysis::default();
        second.trial = "t-1".into();
        second.total_ms = 20;
        second.total_ms_recorded = true;
        let mut third = RoundAnalysis::default();
        third.trial = "t-2".into();
        third.total_ms = 40;
        third.total_ms_recorded = true;
        assert_eq!(trial_durations(&[first, second, third]), vec![30, 40]);
    }

    #[test]
    fn legacy_ungrouped_rounds_are_ignored_when_trials_exist() {
        let mut legacy = RoundAnalysis::default();
        legacy.total_ms = 10;
        legacy.total_ms_recorded = true;
        let mut trial = RoundAnalysis::default();
        trial.trial = "t-1".into();
        trial.total_ms = 40;
        trial.total_ms_recorded = true;
        assert_eq!(trial_durations(&[legacy, trial]), vec![40]);
    }

    #[test]
    fn iqr_reports_spread_only_with_two_samples() {
        assert_eq!(iqr(&[10, 20, 30, 40, 50]), Some(20));
        assert_eq!(iqr(&[42]), None);
        assert_eq!(iqr(&[]), None);
        assert_eq!(iqr(&[5, 5, 5, 5]), Some(0));
    }

    #[test]
    fn quantile_interpolates_between_neighbours() {
        assert_eq!(quantile(&[10, 20, 30, 40, 50], 0.25), Some(20));
        assert_eq!(quantile(&[10, 20], 0.5), Some(15));
        assert_eq!(quantile(&[], 0.5), None);
    }

    #[test]
    fn median_ignores_outliers() {
        assert_eq!(median(&[100, 90, 5000]), 100);
        assert_eq!(median(&[10, 20]), 15);
        assert_eq!(median(&[]), 0);
    }

    #[test]
    fn capability_wins_but_speed_loss_is_measured() {
        let before = arm("before", 2, 100);
        let better = arm("after", 4, 200);
        let comparison = compare_arms(&before, &better);
        assert_eq!(comparison.verdict, Verdict::Adopt);
        assert!(comparison.speed_ratio < 1.0, "slowdown must be reported");
        assert_eq!(comparison.before_ms, 100);
        assert_eq!(comparison.after_ms, 200);

        let weaker = arm("after", 1, 50);
        assert_eq!(compare_arms(&before, &weaker).verdict, Verdict::Reject);

        let equal = arm("after", 2, 200);
        let tied = compare_arms(&before, &equal);
        assert_eq!(tied.verdict, Verdict::Tradeoff);
        assert!(tied.speed_ratio < 1.0);
    }

    #[test]
    fn success_regression_outranks_speed_and_capability() {
        let mut before = arm("before", 1, 100);
        before.success_rate = 1.0;
        let mut after = arm("after", 2, 10);
        after.success_rate = 0.5;
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.success_delta, -0.5);
        assert_eq!(comparison.verdict, Verdict::Reject);
    }

    #[test]
    fn unstable_timing_cannot_produce_a_verdict() {
        let mut before = arm("before", 1, 100);
        before.min_ms = 10;
        before.max_ms = 500;
        let after = arm("after", 2, 90);
        assert_eq!(compare_arms(&before, &after).verdict, Verdict::Unstable);
    }

    #[test]
    fn one_round_legs_cannot_produce_a_verdict() {
        let mut before = arm("before", 1, 100);
        before.rounds = 1;
        let after = arm("after", 2, 10);
        assert_eq!(compare_arms(&before, &after).verdict, Verdict::InsufficientData);
    }

    #[test]
    fn failed_tool_calls_reject_a_change() {
        let mut before = arm("before", 1, 100);
        before.tool_call_success_rate = 1.0;
        let mut after = arm("after", 2, 10);
        after.tool_call_success_rate = 0.5;
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.tool_call_delta, -0.5);
        assert_eq!(comparison.verdict, Verdict::Reject);
    }

    #[test]
    fn same_revision_and_uncommitted_runs_refuse_a_verdict() {
        let before = arm("before", 1, 100);
        let mut same_rev = arm("after", 1, 20);
        same_rev.rev = before.rev.clone();
        let comparison = compare_arms(&before, &same_rev);
        assert_eq!(comparison.verdict, Verdict::NoChange, "same revision is caching");

        let mut uncommitted = arm("after", 2, 20);
        uncommitted.rev = "0123456789abcdef:nogit:clean".into();
        assert_eq!(compare_arms(&before, &uncommitted).verdict, Verdict::Uncommitted);
    }

    #[test]
    fn internal_speed_gain_with_committed_change_is_adopt() {
        let before = arm("before", 1, 100);
        let after = arm("after", 1, 20);
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.function_delta, 0);
        assert_eq!(comparison.verdict, Verdict::Adopt);
        assert_eq!(comparison.reason, "committed internal speed gain");
        assert!(comparison.revert_speed_ratio < 1.0);
    }

    #[test]
    fn different_task_sets_are_not_presented_as_a_verdict() {
        let mut other_tasks = arm("other", 9, 10);
        other_tasks.tasks = vec!["different-task".into()];
        let comparison = compare_arms(&arm("base", 2, 100), &other_tasks);
        assert_eq!(comparison.verdict, Verdict::Incomparable);
        assert!(!comparison.same_tasks);
    }

    #[test]
    fn summarize_and_article_are_derived_from_lines() {
        let lines = vec![
            line(1, "round_start", "a", vec![("available_before".into(), Value::List(vec![]))]),
            line(1, "needs_declared", "a", vec![("names".into(), Value::List(vec!["add".into()]))]),
            line(1, "functions_added", "a", vec![("added".into(), Value::List(vec!["add".into()]))]),
            line(1, "round_end", "a", vec![("total_ms".into(), Value::Num(10))]),
        ];
        let report = summarize(&lines);
        assert_eq!(report.arms.len(), 1);
        assert_eq!(report.arms[0].functions_added, 1);
        assert_eq!(report.arms[0].median_ms, 10);
        assert!(report.to_json().contains("\"model\":\"a\""));
        assert!(report.to_json().contains("\"before_after\":[]"));
        let article = report.render_article("Test article", &["sum-pair".into()]);
        assert!(article.contains("# Test article"));
        assert!(article.contains("10 (1/1)"), "{}", article);
        assert!(article.contains("sum-pair"));
    }

    fn assert_category(
        label: &str,
        mutate: fn(&mut Arm, &mut Arm),
        expected: Verdict,
        reason: &str,
    ) {
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 50);
        mutate(&mut before, &mut after);
        let comparison = compare_arms(&before, &after);
        assert_eq!(
            comparison.verdict, expected,
            "{}: got {:?} ({})",
            label, comparison.verdict, comparison.reason
        );
        assert_eq!(comparison.reason, reason, "{}", label);
    }

    #[test]
    fn benchmark_verdict_category_matrix() {
        assert_category("success drop", |_b, a| a.success_rate = 0.0, Verdict::Reject, "success rate dropped");
        assert_category("echo rise", |_b, a| a.echo_rate = 1.0, Verdict::Reject, "echo rate rose");
        assert_category("tool drop", |_b, a| a.tool_call_success_rate = 0.0, Verdict::Reject, "tool calls regressed");
        assert_category("answer drop", |b, _a| b.answer_rate = 1.0, Verdict::Reject, "answer correctness dropped");
        assert_category("adherence drop", |_b, a| a.adherence_rate = 0.0, Verdict::Reject, "protocol adherence dropped");
        assert_category("cap rise", |_b, a| a.cap_rate = 1.0, Verdict::Reject, "long-task cap hit rate rose");
        assert_category("function drop", |_b, a| a.functions_final = 0, Verdict::Reject, "capability lost");

        assert_category("success gain", |b, _a| b.success_rate = 0.5, Verdict::Adopt, "success improved");
        assert_category("adherence gain", |b, _a| b.adherence_rate = 0.5, Verdict::Adopt, "protocol adherence improved");
        assert_category("answer gain", |_b, a| a.answer_rate = 1.0, Verdict::Adopt, "answer correctness improved");
        assert_category("tool gain", |b, _a| b.tool_call_success_rate = 0.5, Verdict::Adopt, "tool calls improved");
        assert_category("echo drop", |b, _a| b.echo_rate = 1.0, Verdict::Adopt, "echo rate fell");
        assert_category("cap drop", |b, _a| b.cap_rate = 1.0, Verdict::Adopt, "long-task cap hit rate fell");
        assert_category("function gain", |_b, a| a.functions_final = 2, Verdict::Adopt, "capability gained");
        assert_category("speed gain", |_b, _a| {}, Verdict::Adopt, "committed internal speed gain");
        assert_category("speed loss", |_b, a| a.median_ms = 200, Verdict::Tradeoff, "equal capability and quality, slower leg");
        assert_category("tie", |_b, a| a.median_ms = 100, Verdict::Tradeoff, "equal capability, quality and speed");

        assert_category("same revision", |b, a| a.rev = b.rev.clone(), Verdict::NoChange, "same harness revision; speed difference is caching");
        assert_category(
            "dirty revision",
            |_b, a| a.rev = "0123456789abcdef:ccccccc:dirty".into(),
            Verdict::Uncommitted,
            "revision is not a clean git commit",
        );
        assert_category("different tasks", |_b, a| a.tasks = vec!["u".into()], Verdict::Incomparable, "different task sets");
        assert_category("one round", |_b, a| a.rounds = 1, Verdict::InsufficientData, "fewer than two rounds in a leg");
        assert_category("zero timing", |_b, a| a.median_ms = 0, Verdict::InsufficientData, "no timing data in a leg");
        assert_category(
            "unstable timing",
            |_b, a| {
                a.median_ms = 500;
                a.min_ms = 10;
                a.max_ms = 1000;
            },
            Verdict::Unstable,
            "timing spread above 3x",
        );
    }

    #[test]
    fn benchmark_precedence_matrix() {
        assert_category(
            "success drop outranks capability gain",
            |_b, a| {
                a.functions_final = 2;
                a.success_rate = 0.0;
            },
            Verdict::Reject,
            "success rate dropped",
        );
        assert_category(
            "echo rise outranks speed gain",
            |_b, a| a.echo_rate = 1.0,
            Verdict::Reject,
            "echo rate rose",
        );
        assert_category(
            "capability gain outranks speed",
            |_b, a| a.functions_final = 2,
            Verdict::Adopt,
            "capability gained",
        );
        let mut before = arm("before", 1, 100);
        let mut after = arm("after", 1, 50);
        after.rev = before.rev.clone();
        after.success_rate = 1.0;
        before.success_rate = 0.5;
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.verdict, Verdict::NoChange);
        assert_eq!(
            comparison.reason,
            "same harness revision; quality difference not attributable to the harness"
        );
    }

    #[test]
    fn each_missing_quality_category_is_insufficient_data() {
        let cases: Vec<(&str, fn(&mut Arm))> = vec![
            ("success", |a| a.success_samples = 0),
            ("echo", |a| a.echo_samples = 0),
            ("tool", |a| a.tool_call_samples = 0),
            ("answer", |a| a.answer_samples = 0),
            ("adherence", |a| a.adherence_samples = 0),
        ];
        for (label, zero) in cases {
            let before = arm("before", 1, 100);
            let mut after = arm("after", 1, 50);
            zero(&mut after);
            let comparison = compare_arms(&before, &after);
            assert_eq!(comparison.verdict, Verdict::InsufficientData, "{}", label);
            assert_eq!(
                comparison.reason, "quality metric not measured in a leg",
                "{}", label
            );
        }
        let before = arm("before", 1, 100);
        let mut after = arm("after", 1, 50);
        after.functions_final_recorded = false;
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.verdict, Verdict::InsufficientData);
        assert_eq!(comparison.reason, "final inventory not measured in a leg");
    }

    fn tagged_arm(name: &str, model: &str, tag: &str, ms: u128) -> Arm {
        let mut arm = arm(name, 1, ms);
        arm.model = model.into();
        arm.tag = tag.into();
        arm
    }

    #[test]
    fn fixture_legs_are_not_headline_pairs() {
        for fixture in ["alpha", "beta", "self", "strict-need-fixture"] {
            let report = BenchmarkReport {
                arms: vec![
                    tagged_arm("before", fixture, "before", 100),
                    tagged_arm("after", fixture, "after", 50),
                ],
                analysis: Analysis::default(),
            };
            assert!(
                report.before_after().is_empty(),
                "{} must not back a headline verdict",
                fixture
            );
        }
        let real = BenchmarkReport {
            arms: vec![
                tagged_arm("before", "llama", "before", 100),
                tagged_arm("after", "llama", "after", 50),
            ],
            analysis: Analysis::default(),
        };
        assert_eq!(real.before_after().len(), 1);
    }

    #[test]
    fn data_coverage_separates_real_and_fixture_arms() {
        let report = BenchmarkReport {
            arms: vec![
                tagged_arm("before", "llama", "before", 100),
                tagged_arm("after", "llama", "after", 50),
                tagged_arm("before", "alpha", "before", 10),
                tagged_arm("after", "alpha", "after", 5),
            ],
            analysis: Analysis::default(),
        };
        let article = report.render_article("Coverage", &["sum-pair".into()]);
        assert!(article.contains("## Data coverage"), "{}", article);
        assert!(article.contains("real-model arms: 2"), "{}", article);
        assert!(article.contains("fixture/demo arms: 2"), "{}", article);
        assert!(article.contains("fixture legs excluded from verdicts"), "{}", article);
    }

    #[test]
    fn duplicate_legs_do_not_produce_a_pair() {
        let mut before = arm("before", 1, 100);
        before.model = "llama".into();
        before.tag = "before".into();
        let mut after_one = arm("after", 1, 50);
        after_one.model = "llama".into();
        after_one.tag = "after".into();
        let mut after_two = arm("after", 1, 40);
        after_two.model = "llama".into();
        after_two.tag = "after".into();
        after_two.conversation = "conv-after-two".into();
        let report = BenchmarkReport {
            arms: vec![before.clone(), after_one.clone(), after_two],
            analysis: Analysis::default(),
        };
        assert!(
            report.before_after().is_empty(),
            "two after legs must not silently pick one"
        );
        let single = BenchmarkReport {
            arms: vec![before, after_one],
            analysis: Analysis::default(),
        };
        assert_eq!(single.before_after().len(), 1);
    }

    #[test]
    fn shared_conversation_between_phases_is_not_a_verdict() {
        let before = arm("before", 1, 100);
        let mut after = arm("after", 1, 50);
        after.conversation = before.conversation.clone();
        let comparison = compare_arms(&before, &after);
        assert_eq!(comparison.verdict, Verdict::Incomparable);
        assert!(
            comparison.reason.contains("conversation"),
            "{}",
            comparison.reason
        );
        assert!(comparison.same_conversation);
    }
}
