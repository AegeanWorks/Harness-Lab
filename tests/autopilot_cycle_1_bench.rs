use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_1_bench() {
let responses: Vec<&str> = vec!["Task: Add 2 and 3, then write a one-line report of the result. When completely finished, reply with DONE|<short summary>.", "Conversation so far (most recent turns):\nTurn 2 User: The user has finished the task, and it is completely finished.\nTask: The user has finished the task, and it is completely finished.\n\nContinue the work. When it is completely finished, end with a line: DONE|<short summary>\n", "DONE|<short summary>"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
}
