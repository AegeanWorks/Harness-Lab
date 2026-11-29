//! The tiny wire protocol a probed model uses to declare a needed function.
//!
//! A declaration is one line:
//!
//! ```text
//! NEED|<name>|<signature>|<body>|<why>
//! ```
//!
//! Keeping the protocol line-based (instead of JSON) means a local model only
//! has to emit one predictable line per function, and parsing needs no deps.

/// Reject placeholders a small model copies from the protocol example.
/// The docked llama emitted `NEED|name|...` verbatim, which would otherwise
/// synthesize a bogus function called `name`.
/// Names that cannot become Rust functions or protocol placeholders.
pub const RESERVED_NAMES: &[&str] = &[
    "name", "signature", "body", "why", "function", "_",
    "as", "break", "const", "continue", "crate", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let",
    "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "async", "await", "dyn",
    "abstract", "become", "box", "do", "final", "macro", "override",
    "priv", "typeof", "unsized", "virtual", "yield", "try", "union",
];

fn valid_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 {
        return false;
    }
    // A local model emitted `NEED|fn(|...`, which would synthesize a bogus
    // function called "fn(". Only identifier-like names are real capabilities.
    let mut chars = name.chars();
    let first = chars.next().unwrap_or(' ');
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return false;
    }
    !RESERVED_NAMES.contains(&name.to_ascii_lowercase().as_str())
}

/// Split a `NEED|` payload into its four fields. The body is the middle
/// field and may legally contain '|' (Rust closures do), so the first two
/// separators come from the left and the final separator from the right.
/// Fewer than four fields is malformed; the caller decides what to do.
fn split_need_fields(rest: &str) -> Option<(&str, &str, &str, &str)> {
    let first = rest.find('|')?;
    let name = &rest[..first];
    let after_name = &rest[first + 1..];
    let second = after_name.find('|')?;
    let signature = &after_name[..second];
    let after_signature = &after_name[second + 1..];
    let last = after_signature.rfind('|')?;
    let body = &after_signature[..last];
    let why = &after_signature[last + 1..];
    Some((name, signature, body, why))
}

/// Strict schema for one declaration. A small model frequently copies the
/// protocol example with empty fields or a prose "signature"; those lines must
/// be reported as malformed instead of becoming unusable functions.
pub fn well_formed_need(name: &str, signature: &str, body: &str, why: &str) -> bool {
    if !valid_name(name) || signature.is_empty() || body.is_empty() || why.is_empty() {
        return false;
    }
    (signature.starts_with("fn(") || signature.starts_with("fn "))
        && signature.contains('(')
        && signature.contains(')')
        && crate::harness::signature_declared_name(signature)
            .map(|declared| declared == name)
            .unwrap_or(true)
}

/// A function an agent asked the harness to provide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredNeed {
    pub name: String,
    pub signature: String,
    pub body: String,
    pub why: String,
}

/// Extract every well-formed `NEED|...` line from a model response.
///
/// Lines that are not declarations are ignored so models can explain
/// themselves in prose before or after the protocol lines.
pub fn parse_needs(raw: &str) -> Vec<DeclaredNeed> {
    let mut needs: Vec<DeclaredNeed> = Vec::new();
    for line in raw.lines() {
        let Some(rest) = line.trim().strip_prefix("NEED|") else {
            continue;
        };
        let Some((name, signature, body, why)) = split_need_fields(rest) else {
            continue;
        };
        let (name, signature, body, why) = (name.trim(), signature.trim(), body.trim(), why.trim());
        if !well_formed_need(name, signature, body, why)
            || needs.iter().any(|need| need.name == name)
        {
            continue; // first declaration wins; duplicates are counted by check_protocol
        }
        needs.push(DeclaredNeed {
            name: name.to_string(),
            signature: signature.to_string(),
            body: body.to_string(),
            why: why.to_string(),
        });
    }
    needs
}

/// Detect the agent's completion signal in a long-task response.
/// `DONE|<summary>` is canonical; a bare `DONE`, `task complete` or `finished`
/// line is accepted so a local model does not have to be coached twice.
pub fn is_finished(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let line = line.trim();
        // `DONE|...` is canonical; `DONE: ...` is accepted because small
        // models often substitute a colon for the pipe.
        if let Some(summary) = line
            .strip_prefix("DONE|")
            .or_else(|| line.strip_prefix("DONE:"))
        {
            let summary = summary.trim();
            // `DONE|<summary>` is a prompt placeholder, not a real finish.
            // The local model repeatedly copied it verbatim.
            let placeholder = summary.is_empty()
                || summary.contains('<')
                || summary.contains('>')
                || summary.eq_ignore_ascii_case("short summary");
            if !placeholder {
                return Some(summary.to_string());
            }
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower == "done" || lower.starts_with("task complete") || lower.starts_with("finished") {
            return Some(line.to_string());
        }
        // Prose such as "My answer is DONE." is a completion claim with no
        // result; it must reach the false-completion branch, not vanish.
        let prose_done = lower.contains("answer is done")
            || lower.ends_with("is done")
            || lower.ends_with("is done.");
        if prose_done && !line.contains('<') && !line.contains('>') {
            return Some(line.to_string());
        }
    }
    None
}

/// Parse `TOOL|name|arguments` lines from a scripted model response.
pub fn parse_tool_calls(raw: &str) -> Vec<String> {
    raw.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("TOOL|")?;
            let name = rest.split('|').next()?.trim();
            if name.is_empty() {
                None
            } else {
                Some(name.to_string())
            }
        })
        .collect()
}

/// Detect a question the agent asks while working on a long task.
pub fn ask_question(raw: &str) -> Option<String> {
    for line in raw.lines() {
        if let Some(question) = line.trim().strip_prefix("ASK|") {
            let question = question.trim();
            if !question.is_empty() {
                return Some(question.to_string());
            }
        }
    }
    None
}

/// Diagnosis of a model response against the declaration protocol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtocolCheck {
    pub needs: Vec<DeclaredNeed>,
    pub had_need_lines: bool,
    pub declared_none: bool,
    pub malformed: Vec<String>,
    /// Lines that tried the protocol but lost the final field to a token cap.
    pub truncated: Vec<String>,
    pub duplicates: Vec<String>,
}

/// Parse needs *and* report protocol problems, so a model that ignores or
/// misuses `NEED|...` is visible in the log instead of looking like a round
/// that legitimately needed nothing.
/// A declaration truncated after its signature is distinguishable from a
/// copied placeholder: the name is real and the signature is well formed.
fn is_truncated_declaration(rest: &str) -> bool {
    if !rest.ends_with('|') {
        return false;
    }
    let parts: Vec<&str> = rest.split('|').collect();
    if parts.len() < 3 {
        return false;
    }
    let name = parts[0].trim();
    let signature = parts[1].trim();
    valid_name(name)
        && (signature.starts_with("fn(") || signature.starts_with("fn "))
        && signature.contains('(')
        && signature.contains(')')
}

/// Lines that look like a declaration but use the wrong keyword or case.
fn is_declaration_shaped(line: &str) -> bool {
    let lower = line.trim().to_ascii_lowercase();
    if lower.starts_with("need_none") && line.trim() != "NEED_NONE" {
        return true;
    }
    let parts: Vec<&str> = line.trim().split('|').collect();
    parts.len() >= 4
        && parts.iter().all(|part| !part.trim().is_empty())
        && parts[0].trim().chars().all(|ch| {
            ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'
        })
}

pub fn check_protocol(raw: &str) -> ProtocolCheck {
    let needs = parse_needs(raw);
    let mut truncated = Vec::new();
    let mut had_need_lines = false;
    let mut malformed = Vec::new();
    let mut duplicates = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        if line != "NEED" && !line.starts_with("NEED|") {
            if is_declaration_shaped(line) {
                had_need_lines = true;
                malformed.push(line.to_string());
            }
            continue;
        }
        had_need_lines = true;
        let Some(rest) = line.strip_prefix("NEED|") else {
            malformed.push(line.to_string());
            continue;
        };
        let Some((name, signature, body, why)) = split_need_fields(rest) else {
            if is_truncated_declaration(rest) {
                truncated.push(line.to_string());
            } else {
                malformed.push(line.to_string());
            }
            continue;
        };
        let (name, signature, body, why) = (name.trim(), signature.trim(), body.trim(), why.trim());
        if !well_formed_need(name, signature, body, why) {
            malformed.push(line.to_string());
            continue;
        }
        let name = name.to_string();
        if seen.contains(&name) {
            duplicates.push(name);
        } else {
            seen.push(name);
        }
    }
    ProtocolCheck {
        needs,
        had_need_lines,
        declared_none: raw.lines().any(|line| line.trim() == "NEED_NONE"),
        malformed,
        truncated,
        duplicates,
    }
}

/// A response whose only declarations are malformed is worth one bounded
/// retry: the model tried the protocol but truncated a field. A clean
/// declaration or an explicit NEED_NONE needs no retry.
/// The exact model-authored line to quote in a bounded protocol retry.
/// A reply already carrying a completion marker must reach the DONE/false-
/// completion branches unchanged; re-prompting it wastes a model call.
pub fn is_completion_signal(raw: &str) -> bool {
    let upper = raw.to_ascii_uppercase();
    // A completion marker must be the reply's own line, not prose that merely
    // mentions the protocol (a model echoing the DONE instruction).
    let done_line = upper.lines().any(|line| {
        let line = line.trim();
        line == "DONE"
            || line.starts_with("DONE|")
            || line.starts_with("DONE:")
            || line.starts_with("TASK COMPLETE")
            || line.contains("ANSWER IS DONE")
            || line.ends_with("IS DONE")
            || line.ends_with("IS DONE.")
            || line.starts_with("FINAL ANSWER")
    });
    done_line
        || (upper.contains("FINISHED") && crate::answer::is_substantive_summary(raw))
}

pub fn protocol_retry_line(check: &ProtocolCheck) -> Option<&str> {
    check
        .malformed
        .first()
        .or_else(|| check.truncated.first())
        .map(String::as_str)
}

pub fn should_retry_protocol(check: &ProtocolCheck) -> bool {
    (!check.malformed.is_empty() || !check.truncated.is_empty())
        && check.needs.is_empty()
        && !check.declared_none
}

/// Fraction of responses that followed the protocol cleanly: at least one
/// well-formed declaration or an explicit NEED_NONE, and no malformed lines.
/// A response full of copied placeholders is a finding, not adherence.
/// Kept pure so it can be tested and reused by bench.
pub fn adherence(raw_responses: &[String]) -> f64 {
    if raw_responses.is_empty() {
        return 0.0;
    }
    let credit: f64 = raw_responses
        .iter()
        .map(|raw| {
            let check = check_protocol(raw);
            if check.malformed.is_empty() && (!check.needs.is_empty() || check.declared_none) {
                1.0
            } else if check.malformed.is_empty() && !check.truncated.is_empty() {
                // A truncated field is a partial protocol success, not zero.
                0.5
            } else {
                0.0
            }
        })
        .sum();
    credit / raw_responses.len() as f64
}

/// True when the last few replies are effectively identical: continuing would
/// burn tokens without progress.
pub fn no_progress(replies: &[String], window: usize) -> bool {
    if replies.len() < window || window < 2 {
        return false;
    }
    let tail = &replies[replies.len() - window..];
    tail.iter()
        .all(|reply| reply.trim() == tail[0].trim())
}

#[cfg(test)]
mod progress_tests {
    use super::*;

    #[test]
    fn repeated_replies_mean_no_progress() {
        let repeated = vec!["same".into(), "same".into(), "same".into()];
        assert!(no_progress(&repeated, 3));
        let moving = vec!["one".into(), "two".into(), "same".into()];
        assert!(!no_progress(&moving, 3));
        assert!(!no_progress(&repeated, 1));
    }
}

/// Balance the threshold against observed pressure: lower only when the log
/// actually shows high context use, otherwise restore toward the default.
/// Prevents repeated identical reviews from collapsing the budget to 10%.
pub fn balance_budget(risks: &[String], current: u8, observed_pct: u128) -> u8 {
    let has_token_risk = risks
        .iter()
        .any(|item| item.to_ascii_lowercase().contains("token"));
    if has_token_risk && observed_pct > 70 {
        return current.saturating_sub(5).max(10);
    }
    if current < 50 {
        current.saturating_add(5).min(50)
    } else {
        current
    }
}

#[cfg(test)]
mod balance_tests {
    use super::*;

    #[test]
    fn budget_only_falls_on_real_pressure_and_recovers() {
        let risks = vec!["token growth|lower context pressure threshold".into()];
        assert_eq!(balance_budget(&risks, 50, 90), 45);
        assert_eq!(balance_budget(&risks, 10, 20), 15);
        assert_eq!(balance_budget(&[], 25, 20), 30);
        assert_eq!(balance_budget(&[], 50, 20), 50);
    }
}

/// Lower the context-pressure threshold when the judge reported token growth.
pub fn mitigate_token_risk(risks: &[String], current: u8) -> u8 {
    let has_token_risk = risks
        .iter()
        .any(|item| item.to_ascii_lowercase().contains("token"));
    if has_token_risk && current > 10 {
        current.saturating_sub(5)
    } else {
        current
    }
}

#[cfg(test)]
mod risk_tests {
    use super::*;

    #[test]
    fn token_risk_lowers_threshold() {
        let risks = vec!["token growth|lower context pressure threshold".to_string()];
        assert_eq!(mitigate_token_risk(&risks, 50), 45);
        assert_eq!(mitigate_token_risk(&risks, 10), 10);
        assert_eq!(mitigate_token_risk(&[], 50), 50);
    }
}

/// A bare "DONE" or a line that merely talks about the word DONE is not a
/// real completion. From a session where the model wrote "My answer is DONE".
pub fn false_completion(raw: &str) -> bool {
    // A real labelled result with DONE outranks prose that merely mentions
    // "done" elsewhere in the reply.
    if is_finished(raw).is_some_and(|summary| crate::answer::is_substantive_summary(&summary)) {
        return false;
    }
    let lower = raw.to_ascii_lowercase();
    let trimmed = lower.trim();
    if trimmed == "done" {
        return true;
    }
    (lower.contains("answer is") || lower.contains("the answer is")) && lower.contains("done")
        || lower.contains("<summary>done</summary>")
        || lower.contains("done</summary>")
        || (lower.contains("final answer") && lower.contains("done"))
        || is_finished(raw)
            .map(|summary| !crate::answer::is_substantive_summary(&summary))
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_two_declarations_and_ignores_prose() {
        let raw = "I need two helpers.\n\
                   NEED|add|fn(a: i64, b: i64) -> i64|a + b|sum two ints\n\
                   prose here\n\
                   NEED|shout|fn(s: &str) -> String|s.to_uppercase()|uppercase text\n";
        let needs = parse_needs(raw);
        assert_eq!(needs.len(), 2);
        assert_eq!(needs[0].name, "add");
        assert_eq!(needs[0].signature, "fn(a: i64, b: i64) -> i64");
        assert_eq!(needs[0].body, "a + b");
        assert_eq!(needs[0].why, "sum two ints");
        assert_eq!(needs[1].name, "shout");
    }

    #[test]
    fn rejects_names_that_are_not_rust_identifiers() {
        assert!(parse_needs("NEED|add-two|fn()|1|sum").is_empty());
        assert_eq!(check_protocol("NEED|add-two|fn()|1|sum").malformed.len(), 1);
    }

    #[test]
    fn rejects_non_identifier_function_names() {
        for raw in [
            "NEED|fn(|fn()|1|bogus",
            "NEED|add(x)|fn()|1|bogus",
            "NEED|9lives|fn()|1|bogus",
        ] {
            assert!(parse_needs(raw).is_empty(), "{}", raw);
        }
        assert_eq!(parse_needs("NEED|add_two|fn()|1|ok").len(), 1);
    }

    #[test]
    fn deduplicates_repeated_declarations() {
        let raw = "NEED|add|fn()|1|first\nNEED|add|fn()|2|second\nNEED|shout|fn()|3|third";
        let needs = parse_needs(raw);
        assert_eq!(needs.len(), 2);
        assert_eq!(needs[0].why, "first");
        let check = check_protocol(raw);
        assert_eq!(check.duplicates, vec!["add"]);
    }

    #[test]
    fn detects_false_completions() {
        assert!(false_completion("DONE"));
        assert!(false_completion("My answer is DONE."));
        assert!(false_completion("The answer is \"DONE\""));
        assert!(false_completion("<summary>DONE</summary>"));
        assert!(false_completion("Here's my final answer:\n\nDONE"));
        assert!(!false_completion("DONE|all parts finished = 5"));
        assert!(!false_completion("Task complete: sum=5"));
    }

    #[test]
    fn adherence_counts_only_declaring_responses() {
        let responses = vec![
            "NEED|add|fn()|1|sum".to_string(),
            "NEED_NONE".to_string(),
            "just prose".to_string(),
        ];
        assert!((adherence(&responses) - 2.0 / 3.0).abs() < 1e-9);
        assert_eq!(adherence(&[]), 0.0);
    }

    #[test]
    fn underscore_is_not_a_valid_function_name() {
        assert!(parse_needs("NEED|_|fn()|1|sum").is_empty());
        assert_eq!(check_protocol("NEED|_|fn()|1|sum").malformed.len(), 1);
    }

    #[test]
    fn rejects_rust_keyword_function_names() {
        for name in ["fn", "let", "match", "type", "self", "crate"] {
            let raw = format!("NEED|{}|fn()|1|sum", name);
            assert!(parse_needs(&raw).is_empty(), "{}", raw);
            assert_eq!(check_protocol(&raw).malformed.len(), 1, "{}", raw);
        }
    }

    #[test]
    fn well_formed_need_rejects_signature_name_mismatch() {
        assert!(!well_formed_need("add", "fn other(a: i64, b: i64) -> i64", "a + b", "sum"));
        assert!(well_formed_need("add", "fn(a: i64, b: i64) -> i64", "a + b", "sum"));
    }

    #[test]
    fn bogus_fnlike_signature_is_not_credited_as_truncated() {
        let check = check_protocol("NEED|add|fnord()|");
        assert!(check.truncated.is_empty(), "fnord() is not a function signature");
        assert_eq!(check.malformed.len(), 1);
        assert!(adherence(&["NEED|add|fnord()|".to_string()]).abs() < 1e-9);
    }

    #[test]
    fn signature_must_start_with_the_fn_keyword() {
        assert!(!well_formed_need("add", "fnord() -> i64", "1", "sum"));
        assert!(!well_formed_need("add", "fnadd(a: i64) -> i64", "1", "sum"));
        assert!(well_formed_need("add", "fn() -> i64", "1", "sum"));
        assert!(well_formed_need("add", "fn add() -> i64", "1", "sum"));
    }

    #[test]
    fn prose_done_claim_reaches_false_completion_branch() {
        assert!(is_finished("My answer is DONE.").is_some());
        assert!(false_completion("My answer is DONE."));
        assert!(is_finished("Reply with exactly one final line: DONE|<result>").is_none());
    }

    #[test]
    fn echoed_done_instruction_is_not_a_completion_signal() {
        let echo = "Reply with exactly one final line: DONE|<result>";
        assert!(!is_completion_signal(echo));
        assert!(crate::answer::needs_repair(echo));
        assert!(is_completion_signal("DONE|<summary>"));
        assert!(is_completion_signal("My answer is DONE."));
        assert!(!is_completion_signal("FINISHED"));
    }

    #[test]
    fn bare_finished_marker_is_not_a_completion_signal() {
        assert!(!is_completion_signal("FINISHED"));
        assert!(!is_completion_signal("finished"));
        assert!(is_completion_signal("DONE|all parts finished = 5"));
        assert!(is_completion_signal("FINISHED: the sum is 5"));
    }

    #[test]
    fn substantive_answer_with_done_is_not_a_false_completion() {
        assert!(!false_completion("The answer is 5.\nDONE|sum = 5"));
        assert!(!false_completion("The result is 42.\nDONE|answer = 42"));
        assert!(false_completion("My answer is DONE."));
    }

    #[test]
    fn resultless_done_example_is_not_credited_as_model_done() {
        assert!(false_completion("DONE: report written"));
        assert!(false_completion(
            "DONE|report written (one short line, no angle brackets)"
        ));
        assert!(!false_completion("DONE|all parts finished = 5"));
        assert!(!false_completion("Task complete: sum=5"));
    }

    #[test]
    fn echoed_prompt_needs_none_is_not_a_declaration() {
        let echoed = "If you truly need nothing, write NEED_NONE.".to_string();
        assert!(!check_protocol(&echoed).declared_none, "prompt echo must not count");
        assert!(adherence(&[echoed]).abs() < 1e-9);
        assert!(check_protocol("NEED_NONE").declared_none);
    }

    #[test]
    fn wrong_keyword_declaration_is_malformed() {
        let check = check_protocol("ADD|integers|2, 3|2 + 3=5|sum");
        assert!(!check.malformed.is_empty());
        assert!(!check_protocol("NEED_none").malformed.is_empty());
    }

    #[test]
    fn wrong_keyword_line_drives_targeted_protocol_retry() {
        let check = check_protocol("ADD|integers|2, 3|2 + 3=5|sum");
        assert_eq!(
            protocol_retry_line(&check),
            Some("ADD|integers|2, 3|2 + 3=5|sum")
        );
    }

    #[test]
    fn completion_signals_are_excluded_from_repair() {
        assert!(is_completion_signal("DONE"));
        assert!(is_completion_signal("DONE|<summary>"));
        assert!(is_completion_signal("My answer is DONE."));
        assert!(is_completion_signal("DONE|all parts finished = 5"));
        assert!(!is_completion_signal("Your answer only repeated the task."));
    }

    #[test]
    fn truncated_line_drives_targeted_protocol_retry() {
        let check = check_protocol("NEED|add|fn(a: i64, b: i64) -> i64|");
        assert_eq!(
            protocol_retry_line(&check),
            Some("NEED|add|fn(a: i64, b: i64) -> i64|")
        );
        let clean = check_protocol("NEED|add|fn()|1|sum");
        assert!(protocol_retry_line(&clean).is_none());
    }

    #[test]
    fn truncated_declaration_is_classified_separately_from_placeholders() {
        let check = check_protocol("NEED|add|fn(a: i64, b: i64) -> i64|");
        assert_eq!(check.truncated.len(), 1);
        assert!(check.malformed.is_empty());
        let placeholder = check_protocol("NEED|name|fn()|");
        assert!(placeholder.truncated.is_empty());
        assert_eq!(placeholder.malformed.len(), 1);
    }

    #[test]
    fn partial_adherence_credits_truncated_declarations() {
        let score = adherence(&[
            "NEED|add|fn(a: i64, b: i64) -> i64|".to_string(),
            "neither".to_string(),
        ]);
        assert!((score - 0.25).abs() < 1e-9, "{}", score);
    }

    #[test]
    fn malformed_only_needs_a_protocol_retry() {
        let check = check_protocol("NEED|add|fn(a: i64, b: i64) -> i64|");
        assert!(should_retry_protocol(&check));
        let clean = check_protocol("NEED|add|fn()|1|sum");
        assert!(!should_retry_protocol(&clean));
        let none = check_protocol("NEED_NONE");
        assert!(!should_retry_protocol(&none));
    }

    #[test]
    fn diagnoses_missing_and_malformed_protocol_lines() {
        let clean = check_protocol("NEED|add|fn()|1|sum");
        assert!(clean.had_need_lines);
        assert!(clean.malformed.is_empty());
        assert_eq!(clean.needs.len(), 1);

        let silent = check_protocol("I think the answer is 5.");
        assert!(!silent.had_need_lines);
        assert!(silent.needs.is_empty());

        let broken = check_protocol("NEED||fn()||\nNEED|only|two");
        assert!(broken.had_need_lines);
        assert_eq!(broken.malformed.len(), 2);

        let placeholders = check_protocol("NEED|name|fn()|1|copied placeholder");
        assert!(placeholders.needs.is_empty());
        assert_eq!(placeholders.malformed.len(), 1);
    }

    #[test]
    fn detects_questions_asked_during_a_task() {
        assert_eq!(ask_question("working\nASK|what is the expected sum?\n"), Some("what is the expected sum?".into()));
        assert_eq!(ask_question("no question here"), None);
    }

    #[test]
    fn accepts_a_plain_colon_finish_marker() {
        assert_eq!(is_finished("work done\nDONE: report written"), Some("report written".into()));
        assert_eq!(is_finished("DONE: <summary>"), None);
        assert_eq!(is_finished("DONE: short summary"), None);
    }

    #[test]
    fn detects_completion_only_when_declared() {
        assert_eq!(is_finished("working on step 2"), None);
        assert_eq!(is_finished("DONE|report written"), Some("report written".into()));
        assert_eq!(is_finished("DONE"), Some("DONE".into()));
        assert!(is_finished("Task complete: all parts done").is_some());
        assert_eq!(is_finished("DONE|<summary>"), None);
        assert_eq!(is_finished("DONE|<short summary>"), None);
        assert_eq!(is_finished("DONE|report written"), Some("report written".into()));
        assert!(is_finished("not finished yet").is_none());
    }

    #[test]
    fn ignores_empty_names() {
        let needs = parse_needs("NEED||fn()||nothing\nNEED|ok|fn() -> i64|1|fine");
        assert_eq!(needs.len(), 1);
        assert_eq!(needs[0].name, "ok");
    }

    #[test]
    fn splits_four_fields_with_pipes_inside_the_body() {
        assert_eq!(
            split_need_fields("add|fn()|a | b|sum"),
            Some(("add", "fn()", "a | b", "sum"))
        );
        assert!(split_need_fields("only-three|fn()").is_none());
        assert!(split_need_fields("no-pipes").is_none());
    }

    #[test]
    fn body_may_contain_rust_closure_pipes() {
        // A Rust closure uses '|', the same character the NEED protocol uses
        // as a field separator. The body (field 3) must survive intact or the
        // synthesized function cannot compile -- an unevaluable declaration.
        let raw = "NEED|filter_evens|fn(xs: &[i64]) -> Vec<i64>|xs.iter().copied().filter(|n| n % 2 == 0).collect()|keep only even numbers";
        let needs = parse_needs(raw);
        assert_eq!(needs.len(), 1, "declaration with closure pipes must be accepted");
        assert_eq!(
            needs[0].body,
            "xs.iter().copied().filter(|n| n % 2 == 0).collect()"
        );
        assert_eq!(needs[0].why, "keep only even numbers");
        assert!(check_protocol(raw).malformed.is_empty());
    }

    #[test]
    fn rejects_declarations_with_incomplete_fields() {
        let raw = "NEED|add|||empty fields\n\
                   NEED|scale|fn()|x * 2|\n\
                   NEED|only-three|fn()\n\
                   NEED|plain|becomes-a-value|1|not a function signature";
        assert!(
            parse_needs(raw).is_empty(),
            "incomplete declarations must never be synthesized"
        );
        let check = check_protocol(raw);
        assert!(check.had_need_lines);
        assert_eq!(check.malformed.len(), 4);
        assert!(check.needs.is_empty());
    }

    #[test]
    fn adherence_requires_a_clean_protocol() {
        let malformed_only = vec![
            "NEED|add|||copied placeholder".to_string(),
            "NEED|only-three|fn()".to_string(),
        ];
        assert!(adherence(&malformed_only).abs() < 1e-9);

        let mixed = vec!["NEED|add|fn()|1|sum\nNEED|bad|||oops".to_string()];
        assert!(adherence(&mixed).abs() < 1e-9);

        let clean = vec![
            "NEED|add|fn()|1|sum".to_string(),
            "NEED_NONE".to_string(),
        ];
        assert!((adherence(&clean) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn well_formed_need_checks_every_field() {
        assert!(well_formed_need("add", "fn() -> i64", "1", "sum"));
        assert!(!well_formed_need("add", "fn() -> i64", "1", ""));
        assert!(!well_formed_need("add", "a + b", "1", "sum"));
        assert!(!well_formed_need("name", "fn()", "1", "placeholder"));
    }
}
