use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_80_bench() {
let responses: Vec<&str> = vec!["answer from alpha: done", "answer from alpha: done"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
    let lines: Vec<String> = vec!["{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"formatter\"]}}".to_string()];
assert!(harness_lab::analyze::capability_declared(&lines, "formatter"), "capability not logged");
}
