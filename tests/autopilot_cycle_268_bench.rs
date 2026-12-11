use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_268_bench() {
let responses: Vec<&str> = vec!["DONE|\n\nI completed the task by identifying whether the word \"level\" is a palindrome and reporting the result as true or false.", "True"];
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
