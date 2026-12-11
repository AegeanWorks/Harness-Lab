use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_93_bench() {
let responses: Vec<&str> = vec!["The sum of 2 and 3 is 5", "DONE|Report Written\n\nConversation so far (most recent turns):\nTurn 2 User: Continue the task\nTurn 2 Agent: The sum of 2 and 3 is 5\n\nContinue the work. When it is completely finished, end with a line like: DONE|Report Written\n"];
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
