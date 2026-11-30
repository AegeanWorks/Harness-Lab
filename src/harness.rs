//! The harness side: a registry of the functions currently available to an
//! agent. It is snapshotted before and after each round so the log can show
//! exactly how the harness evolved.

use std::collections::BTreeMap;

use crate::needs::{parse_needs, DeclaredNeed};
use crate::tasks::builtin_tasks;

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

/// Split judge-requested capabilities into genuinely new ones and ones the
/// inventory already carries. Re-adding an existing capability is a repeated
/// declaration, not new capability (G-024).
/// Names to tombstone when the compiler rejects the inventory after a cycle.
/// A failed compile means none of this cycle's additions are trustworthy.
/// Arguments for the autopilot compile gate. Verification is included:
/// a function that compiles but returns the wrong result is not a capability.
pub fn compile_gate_args(dir: &str, tasks: &str) -> Vec<String> {
    vec![
        "run".into(),
        "--quiet".into(),
        "--bin".into(),
        "compile_check".into(),
        "--".into(),
        "--dir".into(),
        dir.trim_end_matches('/').into(),
        "--verify".into(),
        tasks.into(),
    ]
}

/// Capability names that can honestly back a generated test assertion.
/// Hash-named fallbacks are excluded even if their body compiles.
pub fn verifiable_capabilities(added: &[String]) -> Vec<String> {
    added
        .iter()
        .filter(|name| {
            !(name.len() > 4
                && name.starts_with("cap_")
                && name[4..].chars().all(|ch| ch.is_ascii_hexdigit()))
        })
        .cloned()
        .collect()
}

pub fn withdrawals_on_compile_failure(compiled: bool, added: &[String]) -> Vec<String> {
    if compiled {
        Vec::new()
    } else {
        added.to_vec()
    }
}

pub fn new_capabilities(requested: &[String], inventory: &[String]) -> (Vec<String>, Vec<String>) {
    let mut fresh = Vec::new();
    let mut present = Vec::new();
    for name in requested {
        if inventory.contains(name) || fresh.contains(name) {
            if !present.contains(name) {
                present.push(name.clone());
            }
        } else {
            fresh.push(name.clone());
        }
    }
    (fresh, present)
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

/// A key with an empty value is not evidence: it names a field that carries
/// no observation. Numeric zero and non-empty values remain real evidence.
fn field_has_value(line: &str, key: &str) -> bool {
    let marker = format!("\"{}\":", key);
    let Some(position) = line.find(&marker) else {
        return false;
    };
    let value = line[position + marker.len()..].trim_start();
    if value.starts_with('"') {
        let inner = value[1..].split('"').next().unwrap_or("");
        return !inner.trim().is_empty();
    }
    !(value.starts_with("[]") || value.starts_with("{}") || value.starts_with("null"))
}

pub fn evidence_supported(lines: &[String], citation: &str) -> bool {
    let field = citation.trim();
    if field.is_empty() {
        return false;
    }
    // A review line is not an observation: it cannot certify a citation it
    // makes about itself.
    let observations: Vec<&String> = lines
        .iter()
        .filter(|line| crate::events::extract_str(line, "kind").as_deref() != Some("ai_analysis"))
        .collect();
    // Judges write `compile_check` as shorthand for the logged kind.
    if field == "compile_check" {
        return observations.iter().any(|line| {
            crate::events::extract_str(line, "kind").as_deref()
                == Some("inventory_compile_check")
                && (field_has_value(line, "passed")
                    || field_has_value(line, "error")
                    || field_has_value(line, "added"))
        });
    }
    // Judge citations use kind.field, e.g. task_step.raw; check both parts.
    if let Some((kind, name)) = field.split_once('.') {
        return observations.iter().any(|line| {
            crate::events::extract_str(line, "kind").as_deref() == Some(kind)
                && field_has_value(line, name)
        });
    }
    observations.iter().any(|line| {
        crate::events::extract_str(line, "kind").as_deref() == Some(field)
            || field_has_value(line, field)
    })
}

/// Check a synthesized function before it enters the inventory. An empty
/// result means the spec is ready to hand on; otherwise each string is a
/// concrete reason it was withheld. Pure so the gate is testable without a
/// compiler, filesystem or model call.
/// Detect format! calls whose argument count differs from the
/// number of plain replacement fields. Named fields are skipped.
/// this runs at the conformance gate, before any compiler or filesystem call.
/// True when a format string uses named or implicit capture fields.
/// Named format arguments (width = 5) are counted as arguments but do not
/// consume a plain replacement field, so arity cannot be inferred.
fn has_named_format_arguments(args: &str) -> bool {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for ch in args.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '=' if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

fn has_named_format_fields(fmt: &str) -> bool {
    let chars: Vec<char> = fmt.chars().collect();
    for index in 0..chars.len() {
        if chars[index] != '{' || chars.get(index + 1) == Some(&'{') {
            continue;
        }
        if let Some(next) = chars.get(index + 1) {
            if next.is_ascii_alphabetic() || *next == '_' {
                return true;
            }
        }
    }
    false
}

/// Count replacement fields, ignoring escaped braces and format specs.
fn count_format_fields(fmt: &str) -> usize {
    let chars: Vec<char> = fmt.chars().collect();
    let mut count = 0;
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '{' {
            if chars.get(index + 1) == Some(&'{') {
                index += 2;
                continue;
            }
            count += 1;
        }
        index += 1;
    }
    count
}

fn format_arity_errors(body: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let mut rest = body;
    while let Some(index) = rest.find("format!(") {
        let after = &rest[index + "format!(".len()..];
        let mut depth = 1i32;
        let mut in_string = false;
        let mut escaped = false;
        let mut end = None;
        for (offset, ch) in after.char_indices() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            match ch {
                '"' => in_string = true,
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(offset);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else { break; };
        let inner = &after[..end];
        rest = &after[end + 1..];
        let Some(open) = inner.find('"') else { continue; };
        let tail = &inner[open + 1..];
        let mut escaped = false;
        let mut close = None;
        for (offset, ch) in tail.char_indices() {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                close = Some(offset);
                break;
            }
        }
        let Some(close) = close else { continue; };
        let fmt = &tail[..close];
        let args_text = tail[close + 1..].trim().strip_prefix(',').unwrap_or("").trim();
        if has_named_format_fields(fmt) || has_named_format_arguments(args_text) {
            continue; // named fields or named arguments: not a safe count
        }
        let placeholders = count_format_fields(fmt);
        let args_text = tail[close + 1..].trim().strip_prefix(',').unwrap_or("").trim();
        let mut args = 0usize;
        if !args_text.is_empty() {
            args = 1;
            let mut depth = 0i32;
            let mut in_string = false;
            let mut escaped = false;
            for ch in args_text.chars() {
                if in_string {
                    if escaped {
                        escaped = false;
                    } else if ch == '\\' {
                        escaped = true;
                    } else if ch == '"' {
                        in_string = false;
                    }
                    continue;
                }
                match ch {
                    '"' => in_string = true,
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth -= 1,
                    ',' if depth == 0 => args += 1,
                    _ => {}
                }
            }
        }
        if args != placeholders {
            errors.push(format!(
                "format! has {} argument(s) but {} placeholder(s)",
                args, placeholders
            ));
        }
    }
    errors
}


/// A recurring answer-shape defect is evidence the harness should gain a
/// finalizer built from an already-verified formatter contract.
pub fn compose_from_repeated_defect(
    repeated: &[(String, String)],
    origin: &str,
    inventory: &[String],
) -> Option<FunctionSpec> {
    let name = "finalize_labelled_answer";
    if inventory.iter().any(|existing| existing == name) {
        return None;
    }
    let matched = repeated.iter().any(|(observed, expected)| {
        observed.to_ascii_lowercase().contains("echo")
            && expected.to_ascii_lowercase().contains("final answer")
    });
    if !matched {
        return None;
    }
    contract_for("format_result", origin)?;
    let spec = FunctionSpec {
        name: name.to_string(),
        signature: "fn(label: &str, value: i64) -> String".into(),
        body: "format!(\"answer: {}\", format_result(label, value))".into(),
        origin: origin.to_string(),
    };
    if conformance_errors(&spec).is_empty() {
        Some(spec)
    } else {
        None
    }
}

/// Reject hash-named fallback stubs: a name like cap_dee2dc with body
/// `x + 1` compiles but is not a capability derived from an observed need.
/// Reject signatures that bind a parameter name twice; rustc would refuse
/// the rendered item even though the body looks executable.
fn duplicate_parameter_errors(signature: &str) -> Vec<String> {
    let Some(params) = signature
        .trim()
        .strip_prefix("fn")
        .and_then(|rest| rest.find('(').map(|index| &rest[index + 1..]))
        .and_then(|rest| rest.split_once(')'))
        .map(|(params, _)| params)
    else {
        return Vec::new();
    };
    let mut names: Vec<&str> = params
        .split(',')
        .filter_map(|part| part.split(':').next())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    names.sort_unstable();
    let before = names.len();
    names.dedup();
    if names.len() < before {
        vec!["signature binds a parameter name more than once".to_string()]
    } else {
        Vec::new()
    }
}

fn stub_capability_errors(spec: &FunctionSpec) -> Vec<String> {
    let name = spec.name.trim();
    let hash_name = name.len() > 4
        && name.starts_with("cap_")
        && name[4..].chars().all(|ch| ch.is_ascii_hexdigit());
    let trivial = matches!(spec.body.trim(), "x + 1" | "x+1");
    if hash_name && trivial {
        vec![format!("'{}' is a generated stub, not a real capability", name)]
    } else {
        Vec::new()
    }
}

/// Filter declarations that can actually enter the inventory. Long-task
/// loops must apply the same gate as probe rounds.
pub fn conforming_additions(
    needs: &[DeclaredNeed],
    inventory: &[String],
    origin: &str,
) -> (Vec<FunctionSpec>, Vec<String>) {
    let mut specs: Vec<FunctionSpec> = Vec::new();
    let mut rejected: Vec<String> = Vec::new();
    for need in needs {
        let spec = FunctionRegistry::from_need(need, origin);
        if inventory.contains(&spec.name) || specs.iter().any(|other| other.name == spec.name) {
            continue;
        }
        if conformance_errors(&spec).is_empty() {
            specs.push(spec);
        } else {
            rejected.push(need.name.clone());
        }
    }
    (specs, rejected)
}

/// The identifier a named signature declares, or None for fn(...).
pub fn signature_declared_name(signature: &str) -> Option<String> {
    let rest = signature.trim().strip_prefix("fn ")?;
    let name: String = rest
        .chars()
        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

pub fn conformance_errors(spec: &FunctionSpec) -> Vec<String> {
    let mut errors = Vec::new();
    let name = spec.name.trim();
    let identifier = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !identifier {
        errors.push(format!("'{}' is not a Rust function name", spec.name));
    }
    if crate::needs::RESERVED_NAMES.contains(&name.to_ascii_lowercase().as_str()) {
        errors.push(format!("'{}' is a reserved Rust keyword", spec.name));
    }
    let signature = spec.signature.trim();
    if !(signature.starts_with("fn(") || signature.starts_with("fn "))
        || !signature.contains('(')
        || !signature.contains(')') {
        errors.push(format!("'{}' is not a function signature", spec.signature));
    }
    if let Some(declared) = signature_declared_name(&spec.signature) {
        if declared != name {
            errors.push(format!(
                "signature name '{}' does not match capability '{}'",
                declared, name
            ));
        }
    }
    // `->` is a valid return arrow, so only flag literal angle placeholders.
    for placeholder in ["<args>", "<ret>", "<body>", "<why>", "<signature>"] {
        if signature.contains(placeholder) {
            errors.push(format!("signature still contains '{}'", placeholder));
        }
    }
    let body = spec.body.trim();
    let executable: String = body
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    if executable.trim().is_empty() {
        errors.push("body has no executable expression".to_string());
    }
    for placeholder in ["TODO", "harness-provided", "<body>", "<why>"] {
        if body.contains(placeholder) {
            errors.push(format!("body still contains '{}'", placeholder));
        }
    }
    errors.extend(format_arity_errors(body));
    errors.extend(duplicate_parameter_errors(signature));
    errors.extend(stub_capability_errors(spec));
    errors
}

/// Recover a real, executable contract for a named capability from the
/// built-in task briefs. A name with no conforming sample declaration is only
/// a request, not a capability: callers must withhold it and log why (G-024).
/// The task briefs are compiled in, so this stays pure (G-001).
pub fn contract_for(name: &str, origin: &str) -> Option<FunctionSpec> {
    let target = name.trim();
    if target.is_empty() {
        return None;
    }
    for task in builtin_tasks() {
        for sample in task.sample_needs {
            for need in parse_needs(&sample) {
                if need.name == target {
                    let spec = FunctionRegistry::from_need(&need, origin);
                    if conformance_errors(&spec).is_empty() {
                        return Some(spec);
                    }
                }
            }
        }
    }
    None
}

/// Insert the declared name into a signature written as `fn(args) -> ret`,
/// so generated source is a valid Rust item rather than an anonymous `fn`.
/// Derive a labelled-result capability when the judge says the answer is
/// unstructured but the arithmetic capability already exists. The body calls
/// the already-verified base function; it is not a fabricated stub.
pub fn compose_from_failure(
    failed_name: &str,
    reason: &str,
    origin: &str,
    inventory: &[String],
) -> Option<FunctionSpec> {
    let lower = reason.to_ascii_lowercase();
    if !["unstructured", "unlabelled", "unlabeled", "label", "format"]
        .iter()
        .any(|keyword| lower.contains(keyword))
    {
        return None;
    }
    let base = failed_name.trim();
    if base.is_empty() || !base.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return None;
    }
    let name = format!("report_{}", base);
    if inventory.contains(&name) {
        return None;
    }
    let contract = contract_for(base, origin)?;
    let signature = contract.signature.trim();
    let params = signature
        .strip_prefix("fn")?
        .trim_start()
        .strip_prefix('(')?
        .split_once(')')?
        .0
        .trim();
    let ret = signature.rsplit_once("->")?.1.trim();
    if params.is_empty() || params.contains('<') {
        return None;
    }
    if !["i64", "u64", "i32", "bool", "String", "&str", "char"].contains(&ret) {
        return None;
    }
    let args: Vec<&str> = params
        .split(',')
        .map(|part| part.split(':').next().unwrap_or("").trim())
        .collect();
    if args.iter().any(|arg| arg.is_empty()) {
        return None;
    }
    let label = if args.contains(&"label") { "report_label" } else { "label" };
    let spec = FunctionSpec {
        name,
        signature: format!("fn({}: &str, {}) -> String", label, params),
        body: format!("format!(\"{{}}={{}}\", {}, {}({}))", label, base, args.join(", ")),
        origin: origin.to_string(),
    };
    if conformance_errors(&spec).is_empty() {
        Some(spec)
    } else {
        None
    }
}


pub fn render_signature(spec: &FunctionSpec) -> String {
    let name = spec.name.trim();
    let signature = spec.signature.trim();
    let rest = signature.strip_prefix("fn").unwrap_or(signature).trim_start();
    // Judges often write `fn name(args)` instead of `fn(args)`; keep that
    // spelling instead of emitting `fn name name(args)`.
    if rest.starts_with(name) && rest[name.len()..].trim_start().starts_with('(') {
        return format!("fn {}", rest);
    }
    format!("fn {}{}", name, rest)
}

/// Render the current inventory as compilable module source. The shell can
/// feed this to `rustc` in a later step; rendering itself stays pure.
pub fn render_module(specs: &[FunctionSpec]) -> String {
    let mut source = String::from("#[allow(dead_code)]\npub mod harness_functions {\n");
    for spec in specs {
        source.push_str(&format!(
            "    pub {} {{\n        {}\n    }}\n",
            render_signature(spec),
            spec.body.trim()
        ));
    }
    source.push_str("}\n");
    source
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
    fn signature_declared_name_parses_named_form() {
        assert_eq!(signature_declared_name("fn add(a: i64) -> i64"), Some("add".into()));
        assert_eq!(signature_declared_name("fn(a: i64) -> i64"), None);
    }

    #[test]
    fn conformance_rejects_named_signature_that_renames_the_capability() {
        let spec = FunctionSpec {
            name: "add".into(),
            signature: "fn other(a: i64, b: i64) -> i64".into(),
            body: "a + b".into(),
            origin: "replay".into(),
        };
        assert!(
            conformance_errors(&spec).iter().any(|e| e.contains("signature name")),
            "{:?}",
            conformance_errors(&spec)
        );
    }

    #[test]
    fn conformance_rejects_fn_prefixed_signature() {
        let spec = FunctionSpec {
            name: "add".into(),
            signature: "fnord() -> i64".into(),
            body: "1".into(),
            origin: "replay".into(),
        };
        let errors = conformance_errors(&spec);
        assert!(errors.iter().any(|e| e.contains("not a function signature")), "{:?}", errors);
    }

    #[test]
    fn conformance_rejects_duplicate_parameters_in_named_signature() {
        let spec = FunctionSpec {
            name: "dup_sum".into(),
            signature: "fn dup_sum(a: i64, a: i64) -> i64".into(),
            body: "a + a".into(),
            origin: "replay".into(),
        };
        let errors = conformance_errors(&spec);
        assert!(
            errors.iter().any(|e| e.contains("binds a parameter name more than once")),
            "{:?}",
            errors
        );
    }

    #[test]
    fn conformance_rejects_reserved_keyword_name() {
        let spec = FunctionSpec {
            name: "fn".into(),
            signature: "fn() -> i64".into(),
            body: "1".into(),
            origin: "replay".into(),
        };
        let errors = conformance_errors(&spec);
        assert!(errors.iter().any(|e| e.contains("reserved Rust keyword")), "{:?}", errors);
    }

    #[test]
    fn compile_check_alias_is_supported_by_a_logged_inventory_check() {
        let lines = vec![r#"{"kind":"inventory_compile_check","payload":{"passed":"false","added":["bad_gate"],"error":"E0308"}}"#.into()];
        assert!(evidence_supported(&lines, "compile_check"));
    }

    #[test]
    fn evidence_supported_rejects_whitespace_only_field_values() {
        let lines = vec![r#"{"kind":"task_step","payload":{"raw":"   "}}"#.into()];
        assert!(!evidence_supported(&lines, "task_step.raw"));
        assert!(!evidence_supported(&lines, "raw"));
        let real = vec![r#"{"kind":"task_step","payload":{"raw":" 5 "}}"#.into()];
        assert!(evidence_supported(&real, "task_step.raw"));
    }

    #[test]
    fn evidence_supported_rejects_empty_field_values() {
        let empty = vec![r#"{"kind":"task_step","payload":{"raw":""}}"#.into()];
        assert!(!evidence_supported(&empty, "task_step.raw"));
        assert!(!evidence_supported(&empty, "raw"));
        let real = vec![r#"{"kind":"task_step","payload":{"raw":"5"}}"#.into()];
        assert!(evidence_supported(&real, "task_step.raw"));
        assert!(evidence_supported(&real, "raw"));
    }

    #[test]
    fn citation_cannot_be_supported_by_its_own_review_line() {
        let lines = vec![r#"{"kind":"ai_analysis","payload":{"evidence":["ai_analysis.evidence"]}}"#.into()];
        assert!(!evidence_supported(&lines, "ai_analysis.evidence"));
    }

    #[test]
    fn evidence_supported_requires_a_logged_field_key() {
        let lines = vec![r#"{"kind":"task_step","payload":{"note":"raw"}}"#.to_string()];
        assert!(!evidence_supported(&lines, "task_step.raw"));
    }

    #[test]
    fn evidence_supported_accepts_kind_qualified_log_field() {
        let lines = vec!["{\"kind\":\"task_step\",\"payload\":{\"raw\":\"5\"}}".to_string()];
        assert!(evidence_supported(&lines, "task_step.raw"));
        assert!(!evidence_supported(&lines, "task_step.prompt_text"));
        assert!(!evidence_supported(&lines, "blind_response.raw"));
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
    fn compile_gate_args_verify_task_results() {
        let args = compile_gate_args("lab/", "tasks.txt");
        assert!(args.windows(2).any(|pair| pair == ["--verify", "tasks.txt"]));
        assert_eq!(args.last().unwrap(), "tasks.txt");
        assert_eq!(args.iter().filter(|a| a.as_str() == "lab").count(), 1);
    }

    #[test]
    fn compose_from_failure_derives_executable_report_from_logged_failure() {
        let inventory = vec!["add".to_string(), "format_result".to_string()];
        let spec = compose_from_failure(
            "add",
            "task understood but output is unstructured",
            "judge",
            &inventory,
        )
        .expect("a composed labelled-result capability");
        assert_eq!(spec.name, "report_add");
        assert!(conformance_errors(&spec).is_empty());
        assert!(spec.body.contains("add(a, b)"));
        assert!(compose_from_failure(
            "cap_dee2dc",
            "task understood but output is unstructured",
            "judge",
            &inventory,
        )
        .is_none());
        assert!(compose_from_failure("add", "arithmetic is wrong", "judge", &inventory).is_none());
    }

    #[test]
    fn compose_from_failure_avoids_duplicate_label_parameter() {
        let inventory = vec!["format_result".to_string()];
        let spec = compose_from_failure("format_result", "answer is unstructured", "judge", &inventory)
            .expect("composed spec");
        assert!(conformance_errors(&spec).is_empty(), "{:?}", conformance_errors(&spec));
        let params = spec
            .signature
            .split_once('(')
            .unwrap()
            .1
            .split_once(')')
            .unwrap()
            .0;
        let names: Vec<&str> = params
            .split(',')
            .map(|part| part.split(':').next().unwrap_or("").trim())
            .collect();
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(names.len(), unique.len(), "{:?}", names);
    }

    #[test]
    fn conformance_rejects_duplicate_parameter_names() {
        let spec = FunctionSpec {
            name: "bad_params".into(),
            signature: "fn(a: i64, a: i64) -> i64".into(),
            body: "a + a".into(),
            origin: "test".into(),
        };
        assert!(!conformance_errors(&spec).is_empty());
    }

    #[test]
    fn compose_from_failure_derives_reports_from_any_conforming_display_contract() {
        let inventory = vec!["add".to_string(), "max_of_two".to_string()];
        let max = compose_from_failure("max_of_two", "labelled result missing", "judge", &inventory)
            .expect("report_max_of_two");
        assert_eq!(max.name, "report_max_of_two");
        assert!(conformance_errors(&max).is_empty());
        let upper = compose_from_failure("uppercase", "answer is unlabelled", "judge", &inventory)
            .expect("report_uppercase");
        assert_eq!(upper.signature, "fn(label: &str, s: &str) -> String");
        assert!(conformance_errors(&upper).is_empty());
        assert!(compose_from_failure("filter_evens", "unstructured answer", "judge", &inventory).is_none());
        assert!(compose_from_failure("add", "arithmetic is wrong", "judge", &inventory).is_none());
    }

    #[test]
    fn long_task_additions_withhold_nonconforming_declarations() {
        let needs = vec![
            DeclaredNeed {
                name: "good".into(),
                signature: "fn(a: i64) -> i64".into(),
                body: "a".into(),
                why: "ok".into(),
            },
            DeclaredNeed {
                name: "bad".into(),
                signature: "fn(a: i64, a: i64) -> i64".into(),
                body: "a + a".into(),
                why: "duplicate parameter".into(),
            },
            DeclaredNeed {
                name: "arity".into(),
                signature: "fn(label: &str) -> String".into(),
                body: "format!(\"{} {}\", label)".into(),
                why: "bad arity".into(),
            },
        ];
        let (specs, rejected) = conforming_additions(&needs, &["existing".to_string()], "model");
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].name, "good");
        assert_eq!(rejected, vec!["bad".to_string(), "arity".to_string()]);
    }

    #[test]
    fn compose_from_repeated_defect_derives_finalizer_from_echo_defect_but_not_a_single_or_duplicate() {
        let pair = ("echoed task".to_string(), "give final answer".to_string());
        let inventory = vec!["format_result".to_string()];
        let spec = compose_from_repeated_defect(&[pair.clone(), pair.clone()], "judge", &inventory)
            .expect("derived finalizer");
        assert_eq!(spec.name, "finalize_labelled_answer");
        assert!(conformance_errors(&spec).is_empty(), "{:?}", conformance_errors(&spec));
        assert!(spec.body.contains("format_result("));
        assert!(compose_from_repeated_defect(
            &[("slow turn".to_string(), "shorter reply".to_string())],
            "judge",
            &inventory,
        )
        .is_none());
        let mut present = inventory.clone();
        present.push("finalize_labelled_answer".to_string());
        assert!(compose_from_repeated_defect(&[pair.clone(), pair], "judge", &present).is_none());
    }

    #[test]
    fn hash_stub_only_capabilities_yield_no_verifiable_claim() {
        assert!(verifiable_capabilities(&["cap_dee2dc".to_string()]).is_empty());
        assert_eq!(
            verifiable_capabilities(&["add".to_string(), "cap_dee2dc".to_string()]),
            vec!["add".to_string()]
        );
    }

    #[test]
    fn hash_named_stub_capability_is_withheld() {
        let spec = FunctionSpec {
            name: "cap_dee2dc".into(),
            signature: "fn(x: i64) -> i64".into(),
            body: "x + 1".into(),
            origin: "judge".into(),
        };
        assert!(!conformance_errors(&spec).is_empty(), "a hash stub is not a capability");
        let real = FunctionSpec {
            name: "increment".into(),
            body: "x + 1".into(),
            ..spec
        };
        assert!(stub_capability_errors(&real).is_empty());
    }

    #[test]
    fn compile_failure_withdraws_every_capability_added_this_cycle() {
        let added = vec!["label_result".to_string(), "sum_pair".to_string()];
        assert_eq!(withdrawals_on_compile_failure(false, &added), added);
        assert!(withdrawals_on_compile_failure(true, &added).is_empty());
    }

    #[test]
    fn new_capabilities_excludes_what_the_inventory_already_has() {
        let requested = vec![
            "formatter".to_string(),
            "add".to_string(),
            "formatter".to_string(),
        ];
        let inventory = vec!["add".to_string()];
        let (fresh, present) = new_capabilities(&requested, &inventory);
        assert_eq!(fresh, vec!["formatter"]);
        assert_eq!(present, vec!["add", "formatter"]);
    }

    #[test]
    fn conformance_accepts_named_format_arguments() {
        let spec = FunctionSpec {
            name: "padded_label".into(),
            signature: "fn(value: i64) -> String".into(),
            body: "format!(\"{:width$}\", value, width = 5)".into(),
            origin: "judge".into(),
        };
        assert!(conformance_errors(&spec).is_empty(), "{:?}", conformance_errors(&spec));
    }

    #[test]
    fn conformance_rejects_format_with_fewer_arguments_than_placeholders() {
        let bad = FunctionSpec {
            name: "label_result".into(),
            signature: "fn(label: &str) -> String".into(),
            body: "format!(\"{} {}\", label)".into(),
            origin: "judge".into(),
        };
        assert!(!conformance_errors(&bad).is_empty(), "two fields, one argument");
        let good = FunctionSpec {
            body: "format!(\"{}: {}\", label, 5)".into(),
            ..bad
        };
        assert!(conformance_errors(&good).is_empty(), "{:?}", conformance_errors(&good));
    }

    #[test]
    fn conformance_rejects_format_with_more_arguments_than_placeholders() {
        let spec = FunctionSpec {
            name: "label_result".into(),
            signature: "fn(label: &str, value: i64) -> String".into(),
            body: "format!(\"{}\", label, value)".into(),
            origin: "judge".into(),
        };
        assert!(!conformance_errors(&spec).is_empty(), "a non-compiling body must be withheld");
    }

    #[test]
    fn conformance_rejects_stubs_and_placeholders() {
        let valid = FunctionSpec {
            name: "add".into(),
            signature: "fn(a: i64, b: i64) -> i64".into(),
            body: "a + b".into(),
            origin: "alpha".into(),
        };
        assert!(conformance_errors(&valid).is_empty());

        let stub = FunctionSpec {
            body: "fn() -> i64 { /* harness-provided: why */ }".into(),
            ..valid.clone()
        };
        assert!(!conformance_errors(&stub).is_empty());

        let comment_only = FunctionSpec {
            body: "  // still thinking".into(),
            ..valid.clone()
        };
        assert!(!conformance_errors(&comment_only).is_empty());

        let placeholder = FunctionSpec {
            signature: "fn(<args>) -> <ret>".into(),
            ..valid.clone()
        };
        assert!(!conformance_errors(&placeholder).is_empty());

        let bad_name = FunctionSpec {
            name: "only-three".into(),
            ..valid.clone()
        };
        assert!(!conformance_errors(&bad_name).is_empty());
    }

    #[test]
    fn contract_for_returns_executable_specs_only_for_known_names() {
        let spec = contract_for("filter_evens", "judge").expect("built-in contract");
        assert_eq!(spec.name, "filter_evens");
        assert_eq!(spec.origin, "judge");
        assert!(spec.body.contains(".filter(|n| n % 2 == 0)"));
        assert!(conformance_errors(&spec).is_empty());
        assert!(contract_for("formatter", "judge").is_none());
        assert!(contract_for("comparison helper", "judge").is_none());
        assert!(contract_for("", "judge").is_none());
    }

    #[test]
    fn every_builtin_task_needs_sample_is_an_executable_contract() {
        let mut count = 0;
        for task in builtin_tasks() {
            for sample in task.sample_needs {
                for need in parse_needs(&sample) {
                    let spec = FunctionRegistry::from_need(&need, "test");
                    assert!(
                        conformance_errors(&spec).is_empty(),
                        "{} has a non-executable sample: {:?}",
                        task.id,
                        conformance_errors(&spec)
                    );
                    count += 1;
                }
            }
        }
        assert_eq!(count, 5);
    }

    #[test]
    fn render_signature_does_not_duplicate_a_name_already_present() {
        // A judge may write `fn name(args)` instead of `fn(args)`.
        let spec = FunctionSpec {
            name: "label_result".into(),
            signature: "fn label_result(label: &str, value: i32) -> String".into(),
            body: "format!(\"{}: {}\", label, value)".into(),
            origin: "judge".into(),
        };
        assert_eq!(
            render_signature(&spec),
            "fn label_result(label: &str, value: i32) -> String"
        );
    }

    #[test]
    fn render_signature_inserts_the_declared_name() {
        let spec = FunctionSpec {
            name: "add".into(),
            signature: "fn(a: i64) -> i64".into(),
            body: "a".into(),
            origin: "alpha".into(),
        };
        assert_eq!(render_signature(&spec), "fn add(a: i64) -> i64");
    }

    #[test]
    fn rendered_module_names_each_function() {
        let spec = FunctionSpec {
            name: "add".into(),
            signature: "fn(a: i64, b: i64) -> i64".into(),
            body: "a + b".into(),
            origin: "alpha".into(),
        };
        let source = render_module(&[spec]);
        assert!(source.contains("pub fn add(a: i64, b: i64) -> i64"));
        assert!(source.contains("a + b"));
        assert!(source.contains("pub mod harness_functions"));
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
