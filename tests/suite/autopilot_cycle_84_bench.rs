use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_84_bench() {
let responses: Vec<&str> = vec!["Yes, you got it right here.", "<summary>\nYour answer is DONE.\n\n</summary>", "DONE", "DONE", "Task: Add 2 and 3, then write a one-line report of the result. When completed, reply with DONE.", "The two-step process and its results. DONE"];
let mut best_ms = u128::MAX;
for _ in 0..5 {
    let started = Instant::now();
    for raw in &responses {
        let _ = check_protocol(raw);
    }
    best_ms = best_ms.min(started.elapsed().as_millis());
}
assert!(best_ms < 1000, "protocol benchmark too slow: {}ms", best_ms);
    let lines: Vec<String> = vec!["{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"formatter\"]}}".to_string()];
assert!(harness_lab::analyze::capability_declared(&lines, "formatter"), "capability not logged");
}
