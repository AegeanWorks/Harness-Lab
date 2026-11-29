use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_85_bench() {
let responses: Vec<&str> = vec!["<summary>The two numbers add up to 18.</summary>", "The answer is DONE|<summary>", "DONE.", "DONE", "DONE", "My answer is:\n<Summary>The result is: 1.2"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
    let lines: Vec<String> = vec!["{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"formatter\"]}}".to_string()];
assert!(harness_lab::analyze::capability_declared(&lines, "formatter"), "capability not logged");
}
