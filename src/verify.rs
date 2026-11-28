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

/// Render a runner that calls each generated function and asserts its result.
/// `Debug` formatting is compared with surrounding quotes removed so both
/// integers and strings use the brief's concise `expected` text.
pub fn render_runner(checks: &[CallCheck], specs: &[FunctionSpec]) -> String {
    let mut source = render_module(specs);
    source.push_str("\nfn main() {\n");
    for check in checks {
        source.push_str(&format!(
            "    let got = format!(\"{{:?}}\", harness_functions::{});\n\
             \x20   let got = got.trim_matches('\"');\n\
             \x20   assert_eq!(got, {}, \"{} failed\");\n\
             \x20   println!(\"ok: {} = {}\");\n",
            check.call,
            format!("{:?}", check.expected),
            check.function,
            check.call,
            check.expected
        ));
    }
    source.push_str("}\n");
    source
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
        assert!(source.contains("ok: add(2, 3) = 5"));
    }
}
