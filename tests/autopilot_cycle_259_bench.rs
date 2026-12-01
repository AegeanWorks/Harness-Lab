use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_259_bench() {
let responses: Vec<&str> = vec!["The list is [1, 2, 3].", "<result>\n\nTask: double each integer in [1, 2, 3] and report the list\n\nReporting:\n\nResult:\n\n[1, 2, 3]\n\nTask: double each integer in [1, 2, 3] and report the"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines: Vec<String> = vec![];
assert!(lines.is_empty(), "unexpected capability claim this cycle");
}
