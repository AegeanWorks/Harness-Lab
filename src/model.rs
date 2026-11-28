//! Pluggable model boundary. A "docked" local model implements [`ModelAdapter`];
//! the harness talks only to this trait, never to a concrete endpoint.

use std::cell::RefCell;
use std::collections::VecDeque;

/// What the agent is shown before it responds.
#[derive(Clone, Debug)]
pub struct TaskBrief {
    pub task_id: String,
    pub prompt: String,
    /// Function names currently available in the harness.
    pub available_functions: Vec<String>,
    /// Which phase this is: `probe`, `answer`, `blind` or `analyze`.
    pub phase: String,
    /// Baseline vs. post-change comparison: `before` or `after`.
    pub tag: String,
    /// Separate conversation/session id. One model or one before/after phase
    /// must never share a conversation with another.
    pub conversation: String,
    /// Step number within a multi-step task (1-based; 0 for single-step).
    pub step: usize,
    /// Total number of steps in the task.
    pub steps_total: usize,
}

impl TaskBrief {
    /// A brief with empty tag and conversation, for callers that do not run
    /// before/after comparisons.
    pub fn plain(task_id: &str, prompt: &str) -> Self {
        Self {
            task_id: task_id.to_string(),
            prompt: prompt.to_string(),
            available_functions: Vec::new(),
            phase: "probe".to_string(),
            tag: String::new(),
            conversation: String::new(),
            step: 0,
            steps_total: 0,
        }
    }
}

/// What an agent returns.
#[derive(Clone, Debug)]
pub struct ModelResponse {
    pub raw: String,
    /// Reported by the model server when available; `None` for scripted runs.
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    /// Wall time of the HTTP call itself, measured at the adapter edge.
    pub call_ms: u128,
    /// Tool/function names the model asked to call in this response.
    pub tool_calls: Vec<String>,
}

impl ModelResponse {
    pub fn scripted(raw: String) -> Self {
        Self {
            raw,
            prompt_tokens: None,
            completion_tokens: None,
            total_tokens: None,
            call_ms: 0,
            tool_calls: Vec::new(),
        }
    }
}

/// The seam every local model adapter implements.
pub trait ModelAdapter {
    fn name(&self) -> &str;
    fn respond(&self, brief: &TaskBrief) -> Result<ModelResponse, String>;
}

/// Deterministic adapter used for tests and demonstrations. It pops one
/// scripted raw response per call, in order.
pub struct ScriptedAdapter {
    name: String,
    responses: RefCell<VecDeque<String>>,
}

impl ScriptedAdapter {
    pub fn new(name: impl Into<String>, responses: Vec<String>) -> Self {
        Self {
            name: name.into(),
            responses: RefCell::new(responses.into_iter().collect()),
        }
    }

    pub fn remaining(&self) -> usize {
        self.responses.borrow().len()
    }
}

impl ModelAdapter for ScriptedAdapter {
    fn name(&self) -> &str {
        &self.name
    }

    fn respond(&self, _brief: &TaskBrief) -> Result<ModelResponse, String> {
        let next = self
            .responses
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| format!("model '{}' has no scripted response left", self.name))?;
        Ok(ModelResponse::scripted(next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripted_adapter_pops_in_order_and_exhausts() {
        let a = ScriptedAdapter::new("local-x", vec!["first".into(), "second".into()]);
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
        assert_eq!(a.respond(&brief).unwrap().raw, "first");
        assert_eq!(a.respond(&brief).unwrap().raw, "second");
        assert!(a.respond(&brief).is_err());
        assert_eq!(a.remaining(), 0);
    }
}
