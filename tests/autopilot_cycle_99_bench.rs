use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_99_bench() {
let responses: Vec<&str> = vec!["The sum of 2 and 3 is 5", "Turn 2 User: Continue the task\nTurn 2 Agent: The sum of 2 and 3 is 5\n\nTurn 3 User: Report the sum of 2 and 3\nTurn 3 Agent: The sum of 2 and 3 is 5\n\nTurn 4 User: Report the sum of 2 and 3\nTurn 4 Agent: The sum of 2 and 3 is 5\n\nTurn 5", "DONE|report written\n\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of 2 and 3 is 5\nTurn 2 User: Continue the task\nTurn 2 Agent: Turn 2 User: Continue the task\nTurn 2 Agent: The sum of 2 and 3 is 5\nTurn 3 User: Report the sum of 2 and 3\nTurn 3 Agen ...[trim"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines = harness_lab::events::EventLog::read_lines(
&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lab/events.jsonl")
).unwrap_or_default();
assert!(harness_lab::analyze::capability_declared(&lines, "label_result"), "capability not logged");
}
