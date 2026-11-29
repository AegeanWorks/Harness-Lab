use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_97_bench() {
let responses: Vec<&str> = vec!["DONE|sum of 2 and 3 is 5"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
    let lines: Vec<String> = vec!["{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"triple_value\"]}}".to_string()];
assert!(harness_lab::analyze::capability_declared(&lines, "triple_value"), "capability not logged");
}
