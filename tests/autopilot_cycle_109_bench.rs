use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_109_bench() {
let responses: Vec<&str> = vec!["The sum of 2 and 3 is 5", "Task: Add two integers and report the sum of 2 and 3"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines = harness_lab::events::EventLog::read_lines(
&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lab/events.jsonl")
).unwrap_or_default();
assert!(harness_lab::analyze::capability_declared(&lines, "labelled_answer"), "capability not logged");
}
