use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_92_bench() {
let responses: Vec<&str> = vec!["\"2 + 3 = 5\"", "\"The sum of 2 and 3 is 5.\"", "Your response is incomplete and \"no restatement.\"", "Two 3.", "The sum of 2 and 3 is 5", "The 2 + 3 sum is 5"];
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
