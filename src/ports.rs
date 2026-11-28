//! Extendability seams. The round driver depends only on these traits, so a
//! new sink, synthesis strategy or model can be plugged in without touching
//! the orchestration.

use std::io;

use crate::events::Value;
use crate::harness::{FunctionRegistry, FunctionSpec};
use crate::needs::DeclaredNeed;

/// Where evidence is written. `EventLog` is the durable default; a test or a
/// remote collector can implement this instead.
pub trait EvidenceSink {
    fn record(
        &mut self,
        round: u64,
        kind: &str,
        model: &str,
        payload: Vec<(String, Value)>,
    ) -> io::Result<u64>;
}

/// How a declared need becomes a harness function.
pub trait FunctionSynthesizer {
    fn synthesize(&self, need: &DeclaredNeed, origin: &str) -> FunctionSpec;
}

/// A judge reviews a completed session and returns protocol lines. An agent
/// (me, Antigravity, Claude) can implement this instead of a local model.
pub trait Judge {
    fn review(&self, prompt: &str) -> Result<String, String>;
}

/// An answerer responds to questions a working agent asks mid-task. The
/// default is the external agent over the conversation bridge.
pub trait Answerer {
    fn answer(&self, question: &str, context: &str) -> Result<String, String>;
}

/// Default strategy: render the declaration in place.
pub struct DefaultSynthesizer;

impl FunctionSynthesizer for DefaultSynthesizer {
    fn synthesize(&self, need: &DeclaredNeed, origin: &str) -> FunctionSpec {
        FunctionRegistry::from_need(need, origin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_synthesizer_keeps_origin_and_body() {
        let need = DeclaredNeed {
            name: "f".into(),
            signature: "fn() -> i64".into(),
            body: "7".into(),
            why: "seven".into(),
        };
        let spec = DefaultSynthesizer.synthesize(&need, "local-x");
        assert_eq!(spec.name, "f");
        assert_eq!(spec.body, "7");
        assert_eq!(spec.origin, "local-x");
    }
}
