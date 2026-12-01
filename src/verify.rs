//! Pure helpers for checking generated functions against task sample answers.
//!
//! Compilation proves the inventory is valid Rust; execution proves it
//! produces the result the task asked for. Rendering stays pure so the shell
//! only has to write a file and invoke `rustc`.

use std::collections::BTreeSet;

use crate::harness::{render_module, FunctionSpec};

/// One executable check: call a generated function and compare its output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallCheck {
    pub function: String,
    pub call: String,
    pub expected: String,
}

/// Parse `answer: name(args) = expected` from a task brief. Checks naming a
/// function that is not in the current inventory are ignored.
pub fn parse_check(line: &str, available: &BTreeSet<String>) -> Option<CallCheck> {
    // Task briefs are tab-separated; the sample answer is the last field.
    let text = line
        .split('\t')
        .filter_map(|field| field.trim().strip_prefix("answer:"))
        .next()
        .map(str::trim)?;
    let (call, expected) = text.split_once('=')?;
    let call = call.trim();
    let expected = expected.trim();
    if call.is_empty() || expected.is_empty() {
        return None;
    }
    let function = call.split('(').next()?.trim().to_string();
    if function.is_empty() || !available.contains(&function) {
        return None;
    }
    Some(CallCheck {
        function,
        call: call.to_string(),
        expected: expected.to_string(),
    })
}

/// Escape text for embedding in a generated Rust string literal. A task
/// sample answer such as format_result("sum", 5) contains quotes; without
/// escaping, the verifier would not compile and nothing would be executable.
fn escape_rust_string(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

/// Render a runner that calls each generated function and asserts its result.
/// `Debug` formatting is compared with surrounding quotes removed so both
/// integers and strings use the brief's concise `expected` text.
pub fn render_runner(checks: &[CallCheck], specs: &[FunctionSpec]) -> String {
    let mut source = render_module(specs);
    source.push_str("\nfn main() {\n");
    for check in checks {
        source.push_str(&format!(
            "    let got = format!(\"{{:?}}\", harness_functions::{0});\n\
             \x20   let got = got.trim_matches('\"');\n\
             \x20   assert_eq!(got, {1}, \"{2} failed\");\n\
             \x20   println!(\"ok: {3} = {4}\");\n",
            check.call,
            format!("{:?}", check.expected),
            check.function,
            escape_rust_string(&check.call),
            escape_rust_string(&check.expected)
        ));
    }
    source.push_str("}\n");
    source
}

/// Normalize an answer for comparison: trim surrounding quotes and
/// punctuation, lowercase, and compare number sequences when both sides are
/// purely numeric (with list punctuation).
fn normalize_answer(text: &str) -> &str {
    text.trim()
        .trim_matches(|ch: char| {
            ch.is_whitespace()
                || ch == '\u{22}'
                || ch == '\u{27}'
                || ch == '`'
                || ch == '.'
                || ch == ';'
                || ch == ':'
        })
        .trim()
}

/// Deterministic second opinion from the task's expected answer.
pub fn ground_truth_verdict(observed: &str, expected: &str) -> &'static str {
    if answers_match(observed, expected) {
        "accept"
    } else {
        "reject"
    }
}

pub fn answers_match(observed: &str, expected: &str) -> bool {
    let observed = normalize_answer(observed);
    let expected = normalize_answer(expected);
    if observed == expected {
        return true;
    }
    // Boolean answers are case-insensitive and yes/no is a true/false alias.
    let canonical_boolean = |text: &str| match text.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" => Some("true"),
        "false" | "no" => Some("false"),
        _ => None,
    };
    if let (Some(left), Some(right)) = (
        canonical_boolean(observed),
        canonical_boolean(expected),
    ) {
        return left == right;
    }
    let numeric = |text: &str| {
        !text.is_empty()
            && text.chars().all(|ch| {
                ch.is_ascii_digit()
                    || ch.is_whitespace()
                    || ch == '['
                    || ch == ']'
                    || ch == '('
                    || ch == ')'
                    || ch == ','
                    || ch == '-'
            })
    };
    if numeric(&observed) && numeric(&expected) {
        let numbers = |text: &str| -> Vec<String> {
            text.split(|ch: char| !ch.is_ascii_digit() && ch != '-')
                .filter(|part| !part.is_empty() && *part != "-")
                .map(String::from)
                .collect()
        };
        return !numbers(&expected).is_empty() && numbers(&observed) == numbers(&expected);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sample_answers_for_available_functions() {
        let available: BTreeSet<String> = ["add".to_string()].into_iter().collect();
        assert_eq!(
            parse_check("answer: add(2, 3) = 5", &available),
            Some(CallCheck {
                function: "add".into(),
                call: "add(2, 3)".into(),
                expected: "5".into(),
            })
        );
        assert_eq!(parse_check("answer: missing(1) = 1", &available), None);
        assert_eq!(parse_check("NEED|add|fn()|1|sum", &available), None);
        assert_eq!(
            parse_check(
                "sum-pair\tadd two integers\tNEED|add|fn()|1|sum\tanswer: add(2, 3) = 5",
                &available
            ),
            Some(CallCheck {
                function: "add".into(),
                call: "add(2, 3)".into(),
                expected: "5".into(),
            })
        );
    }

    #[test]
    fn boolean_answers_are_case_insensitive_and_yes_no_is_an_alias() {
        assert!(answers_match("True", "true"));
        assert!(answers_match("Yes", "true"));
        assert!(answers_match("no", "false"));
        assert!(!answers_match("HARNESS", "harness"));
    }

    #[test]
    fn ground_truth_verdict_compares_the_observed_answer() {
        assert_eq!(ground_truth_verdict("[2, 4, 6]", "[2, 4, 6]"), "accept");
        assert_eq!(ground_truth_verdict("[1, 2, 3]", "[2, 4, 6]"), "reject");
    }

    #[test]
    fn normalize_answer_trims_quotes_punctuation_and_space() {
        assert_eq!(normalize_answer("  \"2.\" "), "2");
        assert_eq!(normalize_answer("[2, 4, 6]"), "[2, 4, 6]");
    }

    #[test]
    fn answers_match_normalizes_numbers_and_lists() {
        assert!(answers_match("2.", "2"));
        assert!(answers_match(" 2 ", "2"));
        assert!(answers_match("[2, 4, 6]", "2, 4, 6"));
        assert!(answers_match("sum=5", "sum=5"));
        assert!(!answers_match("4", "2"));
        assert!(!answers_match("HARNESS", "harness"));
        assert!(!answers_match("The value 4", "2"));
    }

    #[test]
    fn escape_rust_string_escapes_quotes_and_backslashes() {
        assert_eq!(escape_rust_string(r#"a"b\c"#), r#"a\"b\\c"#);
        assert_eq!(escape_rust_string("plain"), "plain");
    }

    #[test]
    fn runner_escapes_quotes_in_printed_call_labels() {
        let spec = FunctionSpec {
            name: "format_result".into(),
            signature: "fn(label: &str, value: i64) -> String".into(),
            body: "format!(\"{label}={value}\")".into(),
            origin: "log".into(),
        };
        let check = CallCheck {
            function: "format_result".into(),
            call: "format_result(\"sum\", 5)".into(),
            expected: "sum=5".into(),
        };
        let source = render_runner(&[check], &[spec]);
        assert!(
            source.contains(r#"println!("ok: format_result(\"sum\", 5) = sum=5");"#),
            "string arguments must be escaped: {}"
        , source
        );
        assert!(!source.contains(r#"println!("ok: format_result("sum""#));
    }

    #[test]
    fn runner_calls_each_function_and_asserts_results() {
        let spec = FunctionSpec {
            name: "add".into(),
            signature: "fn(a: i64, b: i64) -> i64".into(),
            body: "a + b".into(),
            origin: "log".into(),
        };
        let check = CallCheck {
            function: "add".into(),
            call: "add(2, 3)".into(),
            expected: "5".into(),
        };
        let source = render_runner(&[check], &[spec]);
        assert!(source.contains("pub fn add(a: i64, b: i64) -> i64"));
        assert!(source.contains("harness_functions::add(2, 3)"));
        assert!(source.contains("assert_eq!(got, \"5\""));
        assert!(source.contains("ok: add(2, 3) = 5"), "{}", source);
    }
}
