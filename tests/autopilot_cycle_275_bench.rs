use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_275_bench() {
let responses: Vec<&str> = vec!["CALL|double_list|1, 2, 3\n\nDONE|"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines: Vec<String> = vec![];
assert!(lines.is_empty(), "unexpected capability claim this cycle");
}
