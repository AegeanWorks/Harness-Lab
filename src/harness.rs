//! The harness side: a registry of the functions currently available to an
//! agent. It is snapshotted before and after each round so the log can show
//! exactly how the harness evolved.

use std::collections::BTreeMap;

use crate::needs::DeclaredNeed;

/// One function living in the harness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionSpec {
    pub name: String,
    pub signature: String,
    pub body: String,
    pub origin: String,
}

/// Deterministically ordered (by name) collection of harness functions.
#[derive(Debug, Default)]
pub struct FunctionRegistry {
    functions: BTreeMap<String, FunctionSpec>,
}

impl FunctionRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert a function. Returns `true` when the name was not present yet.
    pub fn insert(&mut self, spec: FunctionSpec) -> bool {
        let fresh = !self.functions.contains_key(&spec.name);
        self.functions.insert(spec.name.clone(), spec);
        fresh
    }

    /// Build a registry entry from an agent's declaration.
    pub fn from_need(need: &DeclaredNeed, origin: &str) -> FunctionSpec {
        let body = if need.body.is_empty() {
            format!(
                "{} {{ /* harness-provided: {} */ }}",
                need.signature, need.why
            )
        } else {
            need.body.clone()
        };
        FunctionSpec {
            name: need.name.clone(),
            signature: need.signature.clone(),
            body,
            origin: origin.to_string(),
        }
    }

    pub fn get(&self, name: &str) -> Option<&FunctionSpec> {
        self.functions.get(name)
    }

    pub fn names(&self) -> Vec<String> {
        self.functions.keys().cloned().collect()
    }

    pub fn snapshot(&self) -> Vec<FunctionSpec> {
        self.functions.values().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.functions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }
}

/// Capabilities never used by any reviewed session are removal candidates.
/// Pure: callers decide whether to actually drop them.
pub fn removal_candidates(inventory: &[String], used: &[String]) -> Vec<String> {
    inventory
        .iter()
        .filter(|name| !used.contains(name))
        .cloned()
        .collect()
}

/// Capabilities the judge asked to drop that are actually in the inventory.
pub fn apply_removals(inventory: &[String], drops: &[String]) -> Vec<String> {
    inventory
        .iter()
        .filter(|name| drops.contains(name))
        .cloned()
        .collect()
}

/// True when a judge's evidence citation names a field actually present in
/// the audit log. Stops unverifiable claims from being published as evidence.
pub fn count_task_completed(lines: &[String]) -> usize {
    lines
        .iter()
        .filter(|line| line.contains("\"kind\":\"task_completed\""))
        .count()
}

pub fn evidence_supported(lines: &[String], citation: &str) -> bool {
    let field = citation.trim();
    if field.is_empty() {
        return false;
    }
    lines.iter().any(|line| line.contains(&format!("\"{}\"", field)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_only_requested_removals_present_in_inventory() {
        let inventory = vec!["add".into(), "formatter".into()];
        let drops = vec!["formatter".into(), "reverse".into()];
        assert_eq!(apply_removals(&inventory, &drops), vec!["formatter"]);
    }

    #[test]
    fn counts_completed_tasks() {
        let lines = vec![
            "{\"kind\":\"task_completed\"}".to_string(),
            "{\"kind\":\"task_incomplete\"}".to_string(),
            "{\"kind\":\"task_completed\"}".to_string(),
        ];
        assert_eq!(count_task_completed(&lines), 2);
    }

    #[test]
    fn evidence_must_name_a_logged_field() {
        let lines = vec!["{\"kind\":\"task_step\",\"payload\":{\"raw\":\"answer\"}}".to_string()];
        assert!(evidence_supported(&lines, "raw"));
        assert!(evidence_supported(&lines, "task_step"));
        assert!(!evidence_supported(&lines, "nonexistent_field"));
        assert!(!evidence_supported(&lines, ""));
    }

    #[test]
    fn finds_unused_capabilities_for_removal() {
        let inventory = vec!["add".into(), "formatter".into(), "reverse".into()];
        let used = vec!["add".into()];
        assert_eq!(
            removal_candidates(&inventory, &used),
            vec!["formatter", "reverse"]
        );
        assert!(removal_candidates(&inventory, &inventory).is_empty());
    }

    #[test]
    fn insert_is_ordered_and_reports_freshness() {
        let mut r = FunctionRegistry::new();
        let a = FunctionSpec {
            name: "zeta".into(),
            signature: "fn()".into(),
            body: "1".into(),
            origin: "m".into(),
        };
        let b = FunctionSpec {
            name: "alpha".into(),
            signature: "fn()".into(),
            body: "2".into(),
            origin: "m".into(),
        };
        assert!(r.insert(a));
        assert!(r.insert(b.clone()));
        assert!(!r.insert(b)); // duplicate name
        assert_eq!(r.names(), vec!["alpha", "zeta"]);
        assert_eq!(r.len(), 2);
        assert_eq!(r.snapshot()[0].name, "alpha");
    }

    #[test]
    fn from_need_renders_empty_body_without_a_todo() {
        let need = DeclaredNeed {
            name: "f".into(),
            signature: "fn() -> i64".into(),
            body: String::new(),
            why: "identity".into(),
        };
        let spec = FunctionRegistry::from_need(&need, "local-a");
        assert_eq!(spec.origin, "local-a");
        assert!(spec.body.contains("harness-provided"));
        assert!(!spec.body.contains("TODO"));
    }
}
