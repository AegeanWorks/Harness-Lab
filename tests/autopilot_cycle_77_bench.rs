use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_77_bench() {
let responses: Vec<&str> = vec!["Task: Add 2 and 3, then write a one-line report of the result.\n\nComplete the work:\n\nDONE|<summary>", "answer from alpha: done", "answer from alpha: done"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
    let lines: Vec<String> = vec!["{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"formatter\"]}}".to_string()];
assert!(harness_lab::analyze::capability_declared(&lines, "formatter"), "capability not logged");
}
