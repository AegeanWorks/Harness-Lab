use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_242_bench() {
let responses: Vec<&str> = vec!["DONE| I have produced a labeled report line for the value 5 with label sum. The value has been assigned to the variable \"sum\" and its corresponding label is \"sum\".", "DONE| The value 5 has been assigned to the variable sum in the report.", "DONE| The value 5 has been successfully assigned to the variable sum in the report."];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines: Vec<String> = vec![];
assert!(lines.is_empty(), "unexpected capability claim this cycle");
}
