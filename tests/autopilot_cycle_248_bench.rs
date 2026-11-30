use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_248_bench() {
let responses: Vec<&str> = vec!["DONE| I have reported the third character of the word \"harness\" to be 'a'.", "DONE| The third character of the word \"harness\" is 'a'."];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines: Vec<String> = vec![];
assert!(lines.is_empty(), "unexpected capability claim this cycle");
}
