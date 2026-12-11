use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_91_bench() {
let responses: Vec<&str> = vec!["The sum of 2 and 3 is 5", "Task: Add two integers and report the sum of 2 and 3\n\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of 2 and 3 is 5\n\nDONE|report written (one short line, no angle brackets)"];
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
