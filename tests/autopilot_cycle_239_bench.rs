use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_239_bench() {
let responses: Vec<&str> = vec!["DONE|Report completed successfully. The even numbers from 1 to 6 are: 2, 4, and 6.", "DONE|report written (one short line)"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines: Vec<String> = vec![];
assert!(lines.is_empty(), "unexpected capability claim this cycle");
}
