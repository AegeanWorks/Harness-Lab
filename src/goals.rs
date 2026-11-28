//! Goal triggers: durable definitions of autonomous work that becomes due
//! over time. The `autotrigger` CLI fires due goals through autopilot.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const GOAL_FILE: &str = "goals.json";

/// A single goal and the condition that makes it run again.
#[derive(Clone, Debug, PartialEq)]
pub struct Goal {
    pub id: String,
    pub prompt: String,
    pub task: String,
    pub models: String,
    pub every_secs: u64,
    pub enabled: bool,
    pub last_run_ms: u128,
    pub run_count: u64,
}

fn value_str(text: &str, key: &str) -> String {
    crate::json::string_field(text, key).unwrap_or_default()
}

fn value_num(text: &str, key: &str) -> u128 {
    crate::json::number_field(text, key).unwrap_or(0) as u128
}

/// Parse the goal registry from a small JSON object array.
pub fn parse_goals(text: &str) -> Vec<Goal> {
    let mut goals = Vec::new();
    let mut rest = text;
    while let Some(index) = rest.find("{\"id\":") {
        rest = &rest[index..];
        let end = rest.find('}').unwrap_or(rest.len());
        let object = &rest[..end];
        goals.push(Goal {
            id: value_str(object, "id"),
            prompt: value_str(object, "prompt"),
            task: value_str(object, "task"),
            models: value_str(object, "models"),
            every_secs: value_num(object, "every_secs") as u64,
            enabled: object.contains("\"enabled\":true"),
            last_run_ms: value_num(object, "last_run_ms"),
            run_count: value_num(object, "run_count") as u64,
        });
        rest = &rest[end + 1..];
    }
    goals
}

pub fn to_json(goals: &[Goal]) -> String {
    let items: Vec<String> = goals
        .iter()
        .map(|goal| {
            format!(
                "{{\"id\":\"{}\",\"prompt\":\"{}\",\"task\":\"{}\",\"models\":\"{}\",\"every_secs\":{},\"enabled\":{},\"last_run_ms\":{},\"run_count\":{}}}",
                crate::json::escape(&goal.id),
                crate::json::escape(&goal.prompt),
                crate::json::escape(&goal.task),
                crate::json::escape(&goal.models),
                goal.every_secs,
                goal.enabled,
                goal.last_run_ms,
                goal.run_count
            )
        })
        .collect();
    format!("{{\"goals\":[{}]}}\n", items.join(","))
}

pub fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

/// Pure due check: never fires before the interval has elapsed.
pub fn is_due(goal: &Goal, now: u128) -> bool {
    if !goal.enabled || goal.every_secs == 0 {
        return false;
    }
    now.saturating_sub(goal.last_run_ms) >= goal.every_secs as u128 * 1000
}

pub fn path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(GOAL_FILE)
}

pub fn load() -> Result<Vec<Goal>, String> {
    let path = path();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    Ok(parse_goals(&text))
}

/// Atomic-ish durable write: temp file then rename.
pub fn save(goals: &[Goal]) -> Result<(), String> {
    let path = path();
    let temp = path.with_extension("tmp");
    fs::write(&temp, to_json(goals)).map_err(|e| e.to_string())?;
    fs::rename(&temp, &path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_check_respects_interval_and_enabled() {
        let goal = Goal {
            id: "g".into(),
            prompt: "p".into(),
            task: "t".into(),
            models: "m".into(),
            every_secs: 60,
            enabled: true,
            last_run_ms: 1000,
            run_count: 0,
        };
        assert!(!is_due(&goal, 1000 + 59_000));
        assert!(is_due(&goal, 1000 + 60_000));
        let mut disabled = goal.clone();
        disabled.enabled = false;
        assert!(!is_due(&disabled, 1000 + 120_000));
    }

    #[test]
    fn parses_and_serializes_goals() {
        let goals = vec![Goal {
            id: "g".into(),
            prompt: "keep working".into(),
            task: "long-report".into(),
            models: "llama".into(),
            every_secs: 1800,
            enabled: true,
            last_run_ms: 5,
            run_count: 2,
        }];
        let text = to_json(&goals);
        assert_eq!(parse_goals(&text), goals);
    }
}
