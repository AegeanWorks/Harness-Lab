//! IMPERATIVE SHELL for one round.
//!
//! Every effect lives here: calling the model, reading the clock, mutating the
//! registry and writing evidence. All decisions come from `core.rs`.

use std::io;
use std::time::Instant;

use crate::core::{finish_round, probe_round, Failure, FinishInput, ProbeInput};
use crate::events::Value;
use crate::harness::FunctionRegistry;
use crate::model::{ModelAdapter, TaskBrief};
use crate::needs::DeclaredNeed;
use crate::needs::check_protocol;
use crate::ports::{EvidenceSink, FunctionSynthesizer};
use crate::prompt::{
    build_malformed_retry_prompt, build_prompt, build_retry_prompt, build_short_answer_prompt,
};
use crate::revision;

/// Full before/after evidence for a single model round.
#[derive(Clone, Debug)]
pub struct RoundOutcome {
    pub round: u64,
    pub model: String,
    pub task_id: String,
    pub before_names: Vec<String>,
    pub after_names: Vec<String>,
    pub added_names: Vec<String>,
    pub declared_needs: Vec<DeclaredNeed>,
    pub probe_raw: String,
    pub final_raw: String,
    pub probe_ms: u128,
    pub evolve_ms: u128,
    pub answer_ms: u128,
    pub total_ms: u128,
    pub final_phase: String,
}

impl RoundOutcome {
    pub fn summary(&self) -> String {
        format!(
            "round {r} | model={m} | task={t} | functions {b} -> {a} (+{d}) | probe {pm}ms, evolve {em}ms, answer {am}ms, total {tm}ms | phase={p}",
            r = self.round,
            m = self.model,
            t = self.task_id,
            b = self.before_names.len(),
            a = self.after_names.len(),
            d = self.added_names.len(),
            pm = self.probe_ms,
            em = self.evolve_ms,
            am = self.answer_ms,
            tm = self.total_ms,
            p = self.final_phase,
        )
    }
}

fn fail(
    sink: &mut dyn EvidenceSink,
    round: u64,
    model: &str,
    failure: Failure,
) -> io::Error {
    let _ = sink.record(round, "round_failed", model, failure.payload());
    io::Error::new(io::ErrorKind::Other, failure.message())
}

/// Run a round: model calls and clock reads happen here, decisions in core.
pub fn run_round(
    round: u64,
    task: &TaskBrief,
    adapter: &dyn ModelAdapter,
    registry: &mut FunctionRegistry,
    sink: &mut dyn EvidenceSink,
    synth: &dyn FunctionSynthesizer,
) -> io::Result<RoundOutcome> {
    let model = adapter.name().to_string();
    let total_start = Instant::now();
    let before_names = registry.names();

    // Edge effect 1: ask the model what it needs.
    let probe_brief = TaskBrief {
        task_id: task.task_id.clone(),
        prompt: task.prompt.clone(),
        available_functions: before_names.clone(),
        phase: "probe".into(),
        tag: task.tag.clone(),
        conversation: task.conversation.clone(),
        step: task.step,
        steps_total: task.steps_total,
    };
    let probe_start = Instant::now();
    let mut probe = adapter
        .respond(&probe_brief)
        .map_err(|e| {
            fail(
                sink,
                round,
                &model,
                Failure::Adapter {
                    phase: "probe",
                    reason: e,
                },
            )
        })?;
    let probe_ms = probe_start.elapsed().as_millis();

    // One bounded retry when the model completely ignored the protocol.
    let first_check = check_protocol(&probe.raw);
    if (!first_check.had_need_lines && !first_check.declared_none)
        || crate::needs::should_retry_protocol(&first_check)
        || crate::core::echoes_task(&task.prompt, &probe.raw)
    {
        let retry_prompt = first_check
            .malformed
            .first()
            .map(|line| build_malformed_retry_prompt(&task.prompt, line))
            .unwrap_or_else(|| build_retry_prompt(&task.prompt));
        let retry_brief = TaskBrief {
            task_id: task.task_id.clone(),
            prompt: retry_prompt,
            available_functions: before_names.clone(),
            phase: "retry".into(),
            tag: task.tag.clone(),
            conversation: task.conversation.clone(),
            step: task.step,
            steps_total: task.steps_total,
        };
        let retry_start = Instant::now();
        match adapter.respond(&retry_brief) {
            Ok(retried) => {
                let retry_ms = retry_start.elapsed().as_millis();
                let _ = sink.record(
                    round,
                    "protocol_retry",
                    &model,
                    vec![
                        ("first_raw".into(), Value::Str(probe.raw.clone())),
                        ("retried_raw".into(), Value::Str(retried.raw.clone())),
                        ("retry_ms".into(), Value::Num(retry_ms)),
                        ("conversation".into(), Value::Str(task.conversation.clone())),
                    ],
                );
                probe = retried;
            }
            Err(error) => {
                let _ = sink.record(
                    round,
                    "protocol_retry_failed",
                    &model,
                    vec![("error".into(), Value::Str(error))],
                );
            }
        }
    }

    // Pure decision: interpret the probe and design the delta.
    let probe_tools = crate::needs::parse_tool_calls(&probe.raw);
    let declared: Vec<String> = crate::needs::parse_needs(&probe.raw)
        .iter()
        .map(|need| need.name.clone())
        .collect();
    let probe_tool_success = probe_tools
        .iter()
        .all(|name| before_names.contains(name) || declared.contains(name));

    let core_start = Instant::now();
    let plan = probe_round(
        &ProbeInput {
            task_id: task.task_id.clone(),
            prompt: task.prompt.clone(),
            prompt_text: build_prompt(&probe_brief),
            model: model.clone(),
            tag: task.tag.clone(),
            conversation: task.conversation.clone(),
        harness_rev: revision::current(),
        step: task.step,
        steps_total: task.steps_total,
            before_names: before_names.clone(),
            probe_raw: probe.raw.clone(),
            prompt_tokens: probe.prompt_tokens,
            completion_tokens: probe.completion_tokens,
            context_size: 1024,
            tool_calls: probe_tools.clone(),
            tool_call_success: probe_tool_success,
            probe_call_ms: probe.call_ms,
            probe_ms,
            evolve_ms: 0,
        },
        synth,
        registry,
    )
    .map_err(|e| fail(sink, round, &model, Failure::from(e)))?;
    let evolve_ms = core_start.elapsed().as_millis();

    let needs = plan.needs.clone();
    let added_names: Vec<String> = plan.additions.iter().map(|a| a.name.clone()).collect();
    let after_names = plan.after_names.clone();

    // Edge effect 2 (state mutation): install the decided functions.
    for addition in &plan.additions {
        registry.insert(addition.clone());
    }

    // Edge effect 3: ask the model again with the evolved inventory.
    let answer_brief = TaskBrief {
        task_id: task.task_id.clone(),
        prompt: task.prompt.clone(),
        available_functions: after_names.clone(),
        phase: "answer".into(),
        tag: task.tag.clone(),
        conversation: task.conversation.clone(),
        step: task.step,
        steps_total: task.steps_total,
    };
    let answer_start = Instant::now();
    let mut final_response = adapter
        .respond(&answer_brief)
        .map_err(|e| {
            fail(
                sink,
                round,
                &model,
                Failure::Adapter {
                    phase: "answer",
                    reason: e,
                },
            )
        })?;
    let mut answer_ms = answer_start.elapsed().as_millis();

    // One bounded repair when the answer only restated the task.
    if crate::answer::needs_repair(&final_response.raw) {
        let repair_brief = TaskBrief {
            task_id: task.task_id.clone(),
            prompt: build_short_answer_prompt(&task.prompt),
            available_functions: after_names.clone(),
            phase: "repair".into(),
            tag: task.tag.clone(),
            conversation: task.conversation.clone(),
            step: task.step,
            steps_total: task.steps_total,
        };
        let repair_start = Instant::now();
        match adapter.respond(&repair_brief) {
            Ok(repaired) => {
                answer_ms += repair_start.elapsed().as_millis();
                let _ = sink.record(
                    round,
                    "answer_repair",
                    &model,
                    vec![
                        ("echoed_raw".into(), Value::Str(final_response.raw.clone())),
                        ("repaired_raw".into(), Value::Str(repaired.raw.clone())),
                        ("conversation".into(), Value::Str(task.conversation.clone())),
                    ],
                );
                final_response = repaired;
            }
            Err(error) => {
                let _ = sink.record(
                    round,
                    "answer_repair_failed",
                    &model,
                    vec![("error".into(), Value::Str(error))],
                );
            }
        }
    }

    let total_ms = total_start.elapsed().as_millis();
    let round_plan = finish_round(
        plan,
        &FinishInput {
            answer_raw: final_response.raw.clone(),
            task_prompt: task.prompt.clone(),
            echo_detected: crate::core::echoes_task(&task.prompt, &final_response.raw),
            probe_prompt_tokens: probe.prompt_tokens,
            probe_completion_tokens: probe.completion_tokens,
            answer_prompt_tokens: final_response.prompt_tokens,
            answer_completion_tokens: final_response.completion_tokens,
            answer_call_ms: final_response.call_ms,
            tool_calls: final_response.tool_calls.clone(),
            tool_call_success: final_response
                .tool_calls
                .iter()
                .all(|name| after_names.contains(name)),
            probe_ms,
            evolve_ms,
            answer_ms,
            total_ms,
            functions_before: before_names.len(),
        },
    )
    .map_err(|e| fail(sink, round, &model, Failure::from(e)))?;

    // Edge effect 4: write every drafted event, in order.
    for draft in &round_plan.drafts {
        sink.record(round, draft.kind, &model, draft.payload.clone())?;
    }

    Ok(RoundOutcome {
        round,
        model,
        task_id: task.task_id.clone(),
        before_names,
        after_names,
        added_names,
        declared_needs: needs,
        probe_raw: probe.raw,
        final_raw: final_response.raw,
        probe_ms,
        evolve_ms,
        answer_ms,
        total_ms,
        final_phase: format!("{:?}", round_plan.final_phase),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventLog;
    use crate::model::ScriptedAdapter;
    use crate::ports::DefaultSynthesizer;

    #[test]
    fn round_grows_registry_and_logs_all_phases() {
        let dir = std::env::temp_dir().join(format!("harness-round-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let log_path = dir.join("events.jsonl");
        let _ = std::fs::remove_file(&log_path);

        let mut log = EventLog::open(&log_path).unwrap();
        let mut registry = FunctionRegistry::new();
        let adapter = ScriptedAdapter::new(
            "local-test",
            vec![
                "NEED|add|fn(a: i64, b: i64) -> i64|a + b|sum".into(),
                "answer: add(2,3) = 5".into(),
            ],
        );
        let brief = TaskBrief {
            task_id: "t1".into(),
            prompt: "sum two numbers".into(),
            available_functions: vec![],
            phase: "probe".into(),
            tag: String::new(),
            conversation: String::new(),
            step: 0,
            steps_total: 0,
        };
        let outcome = run_round(1, &brief, &adapter, &mut registry, &mut log, &DefaultSynthesizer).unwrap();

        assert_eq!(outcome.before_names.len(), 0);
        assert_eq!(outcome.after_names, vec!["add"]);
        assert_eq!(outcome.added_names, vec!["add"]);
        assert_eq!(outcome.final_raw, "answer: add(2,3) = 5");
        assert_eq!(outcome.final_phase, "Logged");
        assert!(registry.get("add").is_some());

        let lines = EventLog::read_lines(&log_path).unwrap();
        for kind in ["round_start", "needs_declared", "functions_added", "agent_response", "round_end"] {
            assert!(
                lines.iter().any(|l| l.contains(&format!("\"kind\":\"{}\"", kind))),
                "missing event kind {}",
                kind
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn adapter_failure_logs_round_failed() {
        let dir = std::env::temp_dir().join(format!("harness-fail-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let log_path = dir.join("events.jsonl");
        let _ = std::fs::remove_file(&log_path);
        let mut log = EventLog::open(&log_path).unwrap();
        let adapter = ScriptedAdapter::new("local-fail", vec![]);
        let brief = TaskBrief {
            task_id: "t".into(),
            prompt: "p".into(),
            available_functions: vec![],
            phase: "probe".into(),
            tag: String::new(),
            conversation: String::new(),
            step: 0,
            steps_total: 0,
        };
        let result = run_round(
            1,
            &brief,
            &adapter,
            &mut FunctionRegistry::new(),
            &mut log,
            &DefaultSynthesizer,
        );
        assert!(result.is_err());
        let lines = EventLog::read_lines(&log_path).unwrap();
        assert!(lines.iter().any(|l| {
            l.contains("\"kind\":\"round_failed\"")
                && l.contains("\"failure_kind\":\"adapter\"")
                && l.contains("\"phase\":\"probe\"")
        }));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
