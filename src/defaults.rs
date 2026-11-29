//! Zero-friction defaults: the local model and the agent-as-judge bridge.
//!
//! `autopilot --dir lab` (and `sweep`/`multi`/`blind`) now work without
//! repeating the endpoint or model flags. Every value remains overridable.

use std::collections::HashMap;

/// OpenAI-compatible endpoint served by the local llama.cpp model.
pub const LOCAL_ENDPOINT: &str = "http://127.0.0.1:8250/v1/chat/completions";
pub const LOCAL_API: &str = "openai";
pub const LOCAL_MODELS: &str = "llama";
pub const DEFAULT_TASK: &str = "sum-pair";

/// Read an override, or fall back to `default`. Pure so the precedence rule
/// can be tested without running the CLI.
pub fn value_or(map: &HashMap<String, String>, key: &str, default: &str) -> String {
    map.get(key).cloned().unwrap_or_else(|| default.to_string())
}

/// Timeout handed to per-cycle sessions inside autopilot; the judge bridge
/// needs the same budget as the outer run.
pub fn forwarded_timeout(map: &HashMap<String, String>) -> u64 {
    value_or(map, "timeout", "120").parse().unwrap_or(120)
}

pub fn endpoint(map: &HashMap<String, String>) -> String {
    value_or(map, "endpoint", LOCAL_ENDPOINT)
}

pub fn api(map: &HashMap<String, String>) -> String {
    value_or(map, "api", LOCAL_API)
}

pub fn models(map: &HashMap<String, String>) -> String {
    value_or(map, "models", LOCAL_MODELS)
}

pub fn task(map: &HashMap<String, String>) -> String {
    value_or(map, "task", DEFAULT_TASK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autopilot_forwards_its_timeout_to_each_session() {
        let mut map = HashMap::new();
        assert_eq!(forwarded_timeout(&map), 120);
        map.insert("timeout".to_string(), "600".to_string());
        assert_eq!(forwarded_timeout(&map), 600);
    }

    #[test]
    fn defaults_are_local_and_overridable() {
        let map = HashMap::new();
        assert_eq!(endpoint(&map), LOCAL_ENDPOINT);
        assert_eq!(api(&map), LOCAL_API);
        assert_eq!(models(&map), LOCAL_MODELS);
        assert_eq!(task(&map), DEFAULT_TASK);

        let mut map = HashMap::new();
        map.insert("endpoint".to_string(), "http://example/v1".to_string());
        map.insert("models".to_string(), "other".to_string());
        assert_eq!(endpoint(&map), "http://example/v1");
        assert_eq!(models(&map), "other");
    }
}
