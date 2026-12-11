use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_2_bench() {
let responses: Vec<&str> = vec!["Task: Add 2 and 3, then write a one-line report of the result.\n\nComplete the work:\n\nDONE|<summary>"];
let mut best_ms = u128::MAX;
for _ in 0..5 {
    let started = Instant::now();
    for raw in &responses {
        let _ = check_protocol(raw);
    }
    best_ms = best_ms.min(started.elapsed().as_millis());
}
assert!(best_ms < 1000, "protocol benchmark too slow: {}ms", best_ms);
}
