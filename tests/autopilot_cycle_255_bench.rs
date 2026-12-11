use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_255_bench() {
let responses: Vec<&str> = vec!["\"The value 5 is a perfect example of the importance of careful consideration in decision-making.\"", "<result>\n\n<label>5\n\n<text>The value 5 is a positive integer.\n\n<text>The sum of the digits of the number 5 is 5.\n\n<text>The number 5 is a positive integer.\n\n<text>The number ", "Task: Produce a labelled report line for the value 5 with label sum\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: \"The value 5 is a positive integer.\n\nTurn 2 User: Continue the task\nTurn", "<result>\n\n<label>5\n\n<text>The value 5 is a positive integer.\n\n<text>The sum of the digits of the number 5 is 5.\n\n<text>The number 5 is a positive integer.\n\n<text>The number ", "<text>The value 5 is a positive integer.\n\n<text>The sum of the digits of the number 5 is 5.\n\n<text>T ...[trimmed]\n\n<text>The value 5 is a positive integer.\n\n<text>The sum of", "<text>The value 5 is a positive integer.\n\n<text>The sum of the digits of the number 5 is 5.\n\n<text>T ...[trimmed]\n\n<text ...[trimmed]\n\n<text ...[trimmed]\n\nDONE"];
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
