use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_91_bench() {
let responses: Vec<&str> = vec!["The sum of 2 and 3 is 5", "Task: Add two integers and report the sum of 2 and 3\n\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of 2 and 3 is 5\n\nDONE|report written (one short line, no angle brackets)"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines = harness_lab::events::EventLog::read_lines(
&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lab/events.jsonl")
).unwrap_or_default();

}
