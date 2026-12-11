//! A judge-declared capability is a request until it has an executable
//! contract: a real signature, a compiling body, and a named Rust item.

use harness_lab::harness::{conformance_errors, contract_for, render_module, FunctionRegistry};
use harness_lab::needs::parse_needs;

#[test]
fn name_only_judge_request_has_no_executable_contract() {
    // The 2-field judge form is a request, not a declaration; the parser
    // keeps it out of the function inventory entirely.
    assert!(parse_needs("NEED|comparison helper|the agent compared implicitly").is_empty());
    assert!(contract_for("comparison helper", "judge").is_none());
    assert!(contract_for("formatter", "judge").is_none());
}

#[test]
fn full_judge_contract_renders_a_named_compilable_function() {
    let raw = "NEED|sum_three|fn(a: i64, b: i64, c: i64) -> i64|a + b + c|sum three integers";
    let needs = parse_needs(raw);
    assert_eq!(needs.len(), 1);
    let spec = FunctionRegistry::from_need(&needs[0], "judge");
    assert!(
        conformance_errors(&spec).is_empty(),
        "a full contract must pass the gate: {:?}",
        conformance_errors(&spec)
    );
    let module = render_module(&[spec]);
    assert!(module.contains("pub fn sum_three(a: i64, b: i64, c: i64) -> i64"));
    assert!(!module.contains("pub {"), "no anonymous pub item may be rendered");
}

#[test]
fn built_in_contracts_are_recovered_with_closure_pipes_intact() {
    let spec = contract_for("filter_evens", "judge").expect("built-in contract");
    assert!(spec.body.contains(".filter(|n| n % 2 == 0)"));
    let module = render_module(&[spec]);
    assert!(module.contains("pub fn filter_evens(xs: &[i64]) -> Vec<i64>"));
}
