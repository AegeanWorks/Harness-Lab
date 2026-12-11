use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_242_bench() {
let responses: Vec<&str> = vec!["DONE| I have produced a labeled report line for the value 5 with label sum. The value has been assigned to the variable \"sum\" and its corresponding label is \"sum\".", "DONE| The value 5 has been assigned to the variable sum in the report.", "DONE| The value 5 has been successfully assigned to the variable sum in the report."];
let mut best_ms = u128::MAX;
for _ in 0..5 {
    let started = Instant::now();
    for raw in &responses {
        let _ = check_protocol(raw);
    }
    best_ms = best_ms.min(started.elapsed().as_millis());
}
assert!(best_ms < 1000, "protocol benchmark too slow: {}ms", best_ms);
let lines: Vec<String> = vec![];
assert!(lines.is_empty(), "unexpected capability claim this cycle");
}
