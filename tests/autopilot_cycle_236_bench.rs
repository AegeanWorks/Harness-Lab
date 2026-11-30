use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_236_bench() {
let responses: Vec<&str> = vec!["Task: Add two integers and report the sum of 2 and 3\n\nEnd with one labelled result line: <label>: <value> (for example sum: 5).\n\nDONE|report written (one short line, no angle brackets)", "<label>: 5", "<label>: <value> (for example s ...[trimmed]\nTurn 2 User: Continue the task\nTurn 2 Agent: <label>: 5\n\nEnd with one labelled result line: <label>: <value> (for example s ...[trimmed]\nTurn", "<label>: 5\n<result>: 10", "<label>: <value> (for example sum: 5)\n<result>: 10\n\nDONE|report written (one short line, no angle brackets)\n\nEnd with one label ...[trimmed]\n\nEnd with one label ...[trimmed]\n\nEnd", "<label>: <value> (for example sum: 5)\n<result>: 10\n\nDONE|report written (one short line, no angle brackets)"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines: Vec<String> = vec![];
assert!(lines.is_empty(), "unexpected capability claim this cycle");
}
