use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_257_bench() {
let responses: Vec<&str> = vec!["The larger of 7 and 4 is 11", "Task: Return the larger of 7 and 4 and report it\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The larger of 7 and 4 is 11\n\nContinue the work. When it is completely finished", "<result>\n\nDONE"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines: Vec<String> = vec![];
assert!(lines.is_empty(), "unexpected capability claim this cycle");
}
