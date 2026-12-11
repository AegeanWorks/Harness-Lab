use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_124_bench() {
let responses: Vec<&str> = vec!["The sum of 2 and 3 is 5"];
let mut best_ms = u128::MAX;
for _ in 0..5 {
    let started = Instant::now();
    for raw in &responses {
        let _ = check_protocol(raw);
    }
    best_ms = best_ms.min(started.elapsed().as_millis());
}
assert!(best_ms < 1000, "protocol benchmark too slow: {}ms", best_ms);
let lines: Vec<String> = vec!["{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"finalize_labelled_answer\"]}}".to_string()];
assert!(harness_lab::analyze::capability_declared(&lines, "finalize_labelled_answer"), "capability not logged");
}
