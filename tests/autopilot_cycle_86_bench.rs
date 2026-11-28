use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_86_bench() {
let responses: Vec<&str> = vec!["DONE", "The result is DONE|<summary>", "\"DONE\"", "In the end, we had a 2 + 3, and it was an awesome combination, with the result being 5.", "Sending: 2 + 3", "DONE"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines = harness_lab::events::EventLog::read_lines(
&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lab/events.jsonl")
).unwrap_or_default();
assert!(harness_lab::analyze::capability_declared(&lines, "formatter"), "capability not logged");
}
