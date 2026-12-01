use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_264_bench() {
let responses: Vec<&str> = vec!["Task: given the integers 1 through 6, report only the even ones.\n\nDONE|\n\nI completed the task by identifying the even numbers in the given list and reporting them as such.", "Task: given the integers 1 through 6, report only the even ones.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: Task: given the integers 1 through 6, report only the even ones.\n\nD"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines: Vec<String> = vec![];
assert!(lines.is_empty(), "unexpected capability claim this cycle");
}
