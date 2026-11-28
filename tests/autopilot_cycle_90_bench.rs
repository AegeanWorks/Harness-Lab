use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_90_bench() {
let responses: Vec<&str> = vec!["Task: Add two integers and report the sum of 2 and 3\n\nDONE|report written (one short line, no angle brackets)\n```python\ndef add_two_integers(a, b):\n    return a + b\n\na = 5\nb = 10\n\nprint(f\"Sum of 2 and 3: {add_two_integers(a, b)}\")\n```\n\nOutput: Sum of 5 and 10: 15"];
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
