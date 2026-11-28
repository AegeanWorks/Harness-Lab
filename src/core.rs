//! FUNCTIONAL CORE — pure decisions only.
//!
//! No filesystem, no clock, no randomness, no model calls. Inputs go in,
//! data comes out. The imperative shell (`round.rs`, `main.rs`) performs every
//! effect and writes the drafted events.

use crate::answer::extract_result;
use crate::events::Value;
use crate::harness::{FunctionRegistry, FunctionSpec};
use crate::needs::{check_protocol, DeclaredNeed};
use crate::ports::FunctionSynthesizer;
use crate::state::{Phase, RoundMachine, Signal};

/// A log record as *data*. The shell adds sequence, timestamp and model when
/// it writes it; core never touches an I/O handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventDraft {
    pub kind: &'static str,
    pub payload: Vec<(String, Value)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreError {
    pub from: Phase,
    pub signal: String,
}

/// Explicit, typed model of everything that can go wrong in a round.
/// Both edge failures (the model) and core failures (state machine) become
/// this one value, so the shell never has to invent an error shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Adapter { phase: &'static str, reason: String },
    Decision { from: Phase, signal: String },
}

impl Failure {
    pub fn message(&self) -> String {
        match self {
            Failure::Adapter { phase, reason } => format!("{} failed: {}", phase, reason),
            Failure::Decision { from, signal } => {
                format!("invalid transition from {:?} on {}", from, signal)
            }
        }
    }

    pub fn payload(&self) -> Vec<(String, Value)> {
        match self {
            Failure::Adapter { phase, reason } => vec![
                ("failure_kind".into(), Value::Str("adapter".into())),
                ("phase".into(), Value::Str((*phase).into())),
                ("reason".into(), Value::Str(reason.clone())),
            ],
            Failure::Decision { from, signal } => vec![
                ("failure_kind".into(), Value::Str("decision".into())),
                ("phase".into(), Value::Str(format!("{:?}", from))),
                (
                    "reason".into(),
                    Value::Str(format!("invalid transition on {}", signal)),
                ),
            ],
        }
    }
}

impl From<CoreError> for Failure {
    fn from(error: CoreError) -> Self {
        Failure::Decision {
            from: error.from,
            signal: error.signal,
        }
    }
}

/// Pure check that a logged revision is a real, clean git commit (G-021).
pub fn revision_is_committed(revision: &str) -> bool {
    let parts: Vec<&str> = revision.split(':').collect();
    parts.len() == 3
        && parts[0].len() == 16
        && parts[1].len() >= 7
        && parts[1] != "nogit"
        && parts[2] == "clean"
}

/// Pure check for the most common local-model failure: restating the task
/// instead of producing the result. Derived from the recurring backlog DEFECT.
pub fn echoes_task(prompt: &str, answer: &str) -> bool {
    let normalize = |text: &str| -> String {
        text.to_ascii_lowercase()
            .chars()
            .filter(|ch| ch.is_alphanumeric() || ch.is_whitespace())
            .collect()
    };
    let task = normalize(prompt);
    let reply = normalize(answer);
    if task.chars().count() < 20 || reply.is_empty() {
        return false;
    }
    let prefix: String = task.chars().take(60).collect();
    reply.contains(&prefix)
}

fn step(machine: &mut RoundMachine, signal: Signal) -> Result<(), CoreError> {
    machine.advance(signal).map(|_| ()).map_err(|rejection| CoreError {
        from: rejection.from,
        signal: rejection.signal,
    })
}

/// Everything needed to decide what a probe means. Timings are supplied by
/// the shell — core never reads a clock.
#[derive(Clone, Debug)]
pub struct ProbeInput {
    pub task_id: String,
    pub prompt: String,
    /// The exact rendered prompt shown to the agent, logged for reproduction.
    pub prompt_text: String,
    pub model: String,
    pub tag: String,
    pub conversation: String,
    /// Fingerprint of the harness source that produced this round.
    pub harness_rev: String,
    pub step: usize,
    pub steps_total: usize,
    pub before_names: Vec<String>,
    pub probe_raw: String,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub context_size: u64,
    pub tool_calls: Vec<String>,
    pub tool_call_success: bool,
    pub probe_call_ms: u128,
    pub probe_ms: u128,
    pub evolve_ms: u128,
}

/// Pure result of interpreting a probe and designing the harness delta.
#[derive(Debug)]
pub struct ProbePlan {
    pub needs: Vec<DeclaredNeed>,
    pub had_need_lines: bool,
    pub declared_none: bool,
    pub success: bool,
    pub additions: Vec<FunctionSpec>,
    pub after_names: Vec<String>,
    pub drafts: Vec<EventDraft>,
    pub machine: RoundMachine,
}

/// Interpret `probe_raw`, decide which functions to add, and draft the first
/// three events. Does not mutate the registry.
pub fn probe_round(
    input: &ProbeInput,
    synth: &dyn FunctionSynthesizer,
    registry: &FunctionRegistry,
) -> Result<ProbePlan, CoreError> {
    let mut machine = RoundMachine::new();
    step(&mut machine, Signal::Start)?;

    let mut drafts = Vec::with_capacity(5);
    drafts.push(EventDraft {
        kind: "round_start",
        payload: vec![
            ("task_id".into(), Value::Str(input.task_id.clone())),
            ("prompt".into(), Value::Str(input.prompt.clone())),
            ("prompt_text".into(), Value::Str(input.prompt_text.clone())),
            ("tag".into(), Value::Str(input.tag.clone())),
            ("conversation".into(), Value::Str(input.conversation.clone())),
            ("harness_rev".into(), Value::Str(input.harness_rev.clone())),
            ("step".into(), Value::Num(input.step as u128)),
            ("steps_total".into(), Value::Num(input.steps_total as u128)),
            (
                "available_before".into(),
                Value::List(input.before_names.clone()),
            ),
        ],
    });

    step(&mut machine, Signal::Probed)?;
    let check = check_protocol(&input.probe_raw);
    let needs = check.needs;
    let need_names: Vec<String> = needs.iter().map(|n| n.name.clone()).collect();
    drafts.push(EventDraft {
        kind: "needs_declared",
        payload: vec![
            ("count".into(), Value::Num(needs.len() as u128)),
            ("names".into(), Value::List(need_names)),
            ("had_need_lines".into(), Value::Str(check.had_need_lines.to_string())),
            ("declared_none".into(), Value::Str(check.declared_none.to_string())),
            ("malformed_count".into(), Value::Num(check.malformed.len() as u128)),
            ("malformed".into(), Value::List(check.malformed)),
            ("duplicates".into(), Value::List(check.duplicates)),
            ("raw_probe".into(), Value::Str(input.probe_raw.clone())),
            ("prompt_tokens".into(), Value::Num(input.prompt_tokens.unwrap_or(0) as u128)),
            ("completion_tokens".into(), Value::Num(input.completion_tokens.unwrap_or(0) as u128)),
            ("context_size".into(), Value::Num(input.context_size as u128)),
            (
                "context_pct".into(),
                Value::Num(
                    (input.prompt_tokens.unwrap_or(0).saturating_mul(100) / input.context_size.max(1))
                        as u128,
                ),
            ),
            ("tool_calls".into(), Value::List(input.tool_calls.clone())),
            ("tool_call_success".into(), Value::Str(input.tool_call_success.to_string())),
            ("model_call_ms".into(), Value::Num(input.probe_call_ms)),
            ("probe_ms".into(), Value::Num(input.probe_ms)),
        ],
    });

    step(&mut machine, Signal::Evolved)?;
    let mut additions = Vec::with_capacity(needs.len());
    let mut rejected_names: Vec<String> = Vec::new();
    let mut rejected_errors: Vec<String> = Vec::new();
    for need in &needs {
        let spec = synth.synthesize(need, &input.model);
        // A declaration can parse yet synthesize into a stub a compiler would
        // reject. Withhold it and leave an explicit finding in the log.
        let errors = crate::harness::conformance_errors(&spec);
        if !errors.is_empty() {
            rejected_names.push(spec.name.clone());
            rejected_errors.push(errors.join(" | "));
            continue;
        }
        let already = registry.get(&spec.name).is_some()
            || additions.iter().any(|existing: &FunctionSpec| existing.name == spec.name);
        if !already {
            additions.push(spec);
        }
    }
    if !rejected_names.is_empty() {
        drafts.push(EventDraft {
            kind: "function_rejected",
            payload: vec![
                ("count".into(), Value::Num(rejected_names.len() as u128)),
                ("names".into(), Value::List(rejected_names)),
                ("errors".into(), Value::List(rejected_errors)),
            ],
        });
    }
    let mut after_names = input.before_names.clone();
    after_names.extend(additions.iter().map(|addition| addition.name.clone()));
    after_names.sort();
    after_names.dedup();

    drafts.push(EventDraft {
        kind: "functions_added",
        payload: vec![
            ("count".into(), Value::Num(additions.len() as u128)),
            (
                "added".into(),
                Value::List(additions.iter().map(|a| a.name.clone()).collect()),
            ),
            ("available_after".into(), Value::List(after_names.clone())),
            ("evolve_ms".into(), Value::Num(input.evolve_ms)),
        ],
    });

    let success = !needs.is_empty() || check.declared_none;
    Ok(ProbePlan {
        needs,
        had_need_lines: check.had_need_lines,
        declared_none: check.declared_none,
        success,
        additions,
        after_names,
        drafts,
        machine,
    })
}

/// Effects the shell performed between probe and finish, expressed as data.
#[derive(Clone, Debug)]
pub struct FinishInput {
    pub answer_raw: String,
    pub task_prompt: String,
    pub echo_detected: bool,
    pub probe_prompt_tokens: Option<u64>,
    pub probe_completion_tokens: Option<u64>,
    pub answer_prompt_tokens: Option<u64>,
    pub answer_completion_tokens: Option<u64>,
    pub answer_call_ms: u128,
    pub tool_calls: Vec<String>,
    pub tool_call_success: bool,
    pub probe_ms: u128,
    pub evolve_ms: u128,
    pub answer_ms: u128,
    pub total_ms: u128,
    pub functions_before: usize,
}

/// Pure result of closing a round.
#[derive(Debug)]
pub struct RoundPlan {
    pub drafts: Vec<EventDraft>,
    pub final_phase: Phase,
}

/// Close the state machine and draft the answer + round-end events.
pub fn finish_round(mut plan: ProbePlan, input: &FinishInput) -> Result<RoundPlan, CoreError> {
    step(&mut plan.machine, Signal::Answered)?;
    plan.drafts.push(EventDraft {
        kind: "agent_response",
        payload: vec![
            (
                "available_functions".into(),
                Value::List(plan.after_names.clone()),
            ),
            ("raw".into(), Value::Str(input.answer_raw.clone())),
            ("echo_detected".into(), Value::Str(input.echo_detected.to_string())),
            ("prompt_tokens".into(), Value::Num(input.answer_prompt_tokens.unwrap_or(0) as u128)),
            ("completion_tokens".into(), Value::Num(input.answer_completion_tokens.unwrap_or(0) as u128)),
            ("tool_calls".into(), Value::List(input.tool_calls.clone())),
            ("tool_call_success".into(), Value::Str(input.tool_call_success.to_string())),
            ("model_call_ms".into(), Value::Num(input.answer_call_ms)),
            ("answer_ms".into(), Value::Num(input.answer_ms)),
        ],
    });

    plan.drafts.push(EventDraft {
        kind: "round_end",
        payload: vec![
            ("functions_before".into(), Value::Num(input.functions_before as u128)),
            ("functions_after".into(), Value::Num(plan.after_names.len() as u128)),
            ("functions_added".into(), Value::Num(plan.additions.len() as u128)),
            ("probe_ms".into(), Value::Num(input.probe_ms)),
            ("evolve_ms".into(), Value::Num(input.evolve_ms)),
            ("answer_ms".into(), Value::Num(input.answer_ms)),
            ("total_ms".into(), Value::Num(input.total_ms)),
            (
                "success".into(),
                Value::Str((plan.success && !input.echo_detected).to_string()),
            ),
            ("echo_detected".into(), Value::Str(input.echo_detected.to_string())),
            (
                "final_answer".into(),
                Value::Str(extract_result(&input.answer_raw).unwrap_or_default()),
            ),
            (
                "prompt_tokens_total".into(),
                Value::Num(
                    (input.probe_prompt_tokens.unwrap_or(0) + input.answer_prompt_tokens.unwrap_or(0))
                        as u128
                ),
            ),
            (
                "completion_tokens_total".into(),
                Value::Num(
                    (input.probe_completion_tokens.unwrap_or(0)
                        + input.answer_completion_tokens.unwrap_or(0)) as u128
                ),
            ),
        ],
    });

    step(&mut plan.machine, Signal::Logged)?;
    Ok(RoundPlan {
        drafts: plan.drafts,
        final_phase: plan.machine.phase,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::DefaultSynthesizer;

    fn probe(raw: &str) -> ProbeInput {
        ProbeInput {
            task_id: "t".into(),
            prompt: "p".into(),
            prompt_text: "rendered prompt".into(),
            model: "m".into(),
            tag: "before".into(),
            conversation: "c1".into(),
            harness_rev: "rev-before".into(),
            step: 1,
            steps_total: 2,
            before_names: vec![],
            probe_raw: raw.into(),
            prompt_tokens: Some(100),
            completion_tokens: Some(5),
            context_size: 1024,
            tool_calls: vec![],
            tool_call_success: true,
            probe_call_ms: 1,
            probe_ms: 1,
            evolve_ms: 2,
        }
    }

    struct StubSynthesizer;

    impl crate::ports::FunctionSynthesizer for StubSynthesizer {
        fn synthesize(&self, need: &DeclaredNeed, origin: &str) -> FunctionSpec {
            FunctionSpec {
                name: need.name.clone(),
                signature: need.signature.clone(),
                body: "/* harness-provided: stub */".into(),
                origin: origin.into(),
            }
        }
    }

    #[test]
    fn nonconforming_generated_functions_are_withheld() {
        let registry = FunctionRegistry::new();
        let plan = probe_round(
            &probe("NEED|add|fn()|1|sum"),
            &StubSynthesizer,
            &registry,
        )
        .unwrap();
        assert!(plan.additions.is_empty(), "a stub must not enter the inventory");
        assert!(plan.after_names.is_empty());
        assert!(
            plan.drafts.iter().any(|draft| draft.kind == "function_rejected"),
            "the rejection must be logged as a finding"
        );
    }

    #[test]
    fn core_is_deterministic_and_pure() {
        let registry = FunctionRegistry::new();
        let a = probe_round(&probe("NEED|add|fn()|1|sum"), &DefaultSynthesizer, &registry).unwrap();
        let b = probe_round(&probe("NEED|add|fn()|1|sum"), &DefaultSynthesizer, &registry).unwrap();
        assert_eq!(a.needs, b.needs);
        assert_eq!(a.additions, b.additions);
        assert_eq!(a.after_names, b.after_names);
        assert_eq!(a.drafts, b.drafts);
        assert!(registry.is_empty(), "core must not mutate the registry");
    }

    #[test]
    fn core_computes_before_after_delta() {
        let mut registry = FunctionRegistry::new();
        registry.insert(FunctionSpec {
            name: "existing".into(),
            signature: String::new(),
            body: String::new(),
            origin: "prior".into(),
        });
        let input = ProbeInput {
            before_names: vec!["existing".into()],
            ..probe("NEED|existing|fn()|1|dup\nNEED|new|fn()|2|fresh")
        };
        let plan = probe_round(&input, &DefaultSynthesizer, &registry).unwrap();
        assert_eq!(plan.additions.len(), 1);
        assert_eq!(plan.additions[0].name, "new");
        assert_eq!(plan.after_names, vec!["existing", "new"]);

        let finished = finish_round(
            plan,
            &FinishInput {
                answer_raw: "ok".into(),
                task_prompt: "add two integers".into(),
                echo_detected: false,
                probe_prompt_tokens: Some(100),
                probe_completion_tokens: Some(5),
                answer_prompt_tokens: Some(120),
                answer_completion_tokens: Some(8),
                answer_call_ms: 1,
                tool_calls: vec![],
                tool_call_success: true,
                probe_ms: 1,
                evolve_ms: 2,
                answer_ms: 3,
                total_ms: 6,
                functions_before: 1,
            },
        )
        .unwrap();
        assert_eq!(finished.drafts.len(), 5);
        assert_eq!(finished.final_phase, Phase::Logged);
        let end = finished.drafts.last().unwrap();
        assert!(end.payload.contains(&("functions_before".into(), Value::Num(1))));
        assert!(end.payload.contains(&("functions_after".into(), Value::Num(2))));
    }

    #[test]
    fn detects_task_echo_in_answers() {
        let prompt = "Add two integers and report the sum of 2 and 3";
        assert!(echoes_task(prompt, "Task: add two integers and report the sum of 2 and 3"));
        assert!(!echoes_task(prompt, "Sum = 5"));
        assert!(!echoes_task("short", "short"));
    }

    #[test]
    fn echoed_answers_are_not_successes() {
        let plan = probe_round(&probe("NEED|add|fn()|1|sum"), &DefaultSynthesizer, &FunctionRegistry::new()).unwrap();
        let finished = finish_round(
            plan,
            &FinishInput {
                answer_raw: "Task: add two integers and report the sum".into(),
                task_prompt: "add two integers and report the sum".into(),
                echo_detected: true,
                probe_prompt_tokens: None,
                probe_completion_tokens: None,
                answer_prompt_tokens: None,
                answer_completion_tokens: None,
                answer_call_ms: 0,
                tool_calls: vec![],
                tool_call_success: true,
                probe_ms: 0,
                evolve_ms: 0,
                answer_ms: 0,
                total_ms: 0,
                functions_before: 0,
            },
        )
        .unwrap();
        let end = finished.drafts.last().unwrap();
        assert!(end.payload.contains(&("success".into(), Value::Str("false".into()))));
    }

    #[test]
    fn only_committed_clean_revisions_are_valid() {
        assert!(revision_is_committed("0123456789abcdef:abc1234:clean"));
        assert!(!revision_is_committed("0123456789abcdef:abc1234:dirty"));
        assert!(!revision_is_committed("0123456789abcdef:nogit:clean"));
        assert!(!revision_is_committed("bad:abc1234:clean"));
    }

    #[test]
    fn failures_are_typed_and_loggable() {
        let adapter = Failure::Adapter {
            phase: "probe",
            reason: "timeout".into(),
        };
        assert_eq!(adapter.message(), "probe failed: timeout");
        assert!(adapter.payload().contains(&("failure_kind".into(), Value::Str("adapter".into()))));

        let decision = Failure::from(CoreError {
            from: Phase::Idle,
            signal: "Answered".into(),
        });
        assert!(decision.message().contains("invalid transition"));
        assert!(decision.payload().contains(&("failure_kind".into(), Value::Str("decision".into()))));
    }

    #[test]
    fn core_refuses_to_finish_an_unprobed_round() {
        let mut plan = probe_round(&probe(""), &DefaultSynthesizer, &FunctionRegistry::new()).unwrap();
        plan.machine = RoundMachine::new();
        let result = finish_round(
            plan,
            &FinishInput {
                answer_raw: String::new(),
                task_prompt: "add two integers".into(),
                echo_detected: false,
                probe_prompt_tokens: None,
                probe_completion_tokens: None,
                answer_prompt_tokens: None,
                answer_completion_tokens: None,
                answer_call_ms: 0,
                tool_calls: vec![],
                tool_call_success: true,
                probe_ms: 0,
                evolve_ms: 0,
                answer_ms: 0,
                total_ms: 0,
                functions_before: 0,
            },
        );
        assert!(result.is_err());
    }
}
