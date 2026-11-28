use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_84_bench() {
let responses: Vec<&str> = vec!["Yes, you got it right here.", "<summary>\nYour answer is DONE.\n\n</summary>", "DONE", "DONE", "Task: Add 2 and 3, then write a one-line report of the result. When completed, reply with DONE.", "The two-step process and its results. DONE"];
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
