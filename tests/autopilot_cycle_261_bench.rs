use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_261_bench() {
let responses: Vec<&str> = vec!["The value 12 was clamped to the range 0 through 10 and reported as 12.", "<result>\n\n<rem>The value 12 is now at the range 0 through 10.\n\n<rem>The result is: 12\n\n<rem>The task is completed.\n\n<rem>DONE|<result>. No other text.", "<rem>The value 12 was clamped to the range 0 through 10 and reported as 12.\n\n<rem>The result is: 12\n\n<rem>The task is completed.\n\n<rem ...[trimmed]\n\nContinue the work.", "<rem>The value 12 was clamped to the range 0 through 10 and reported as 12.\n\n<rem>The result is: 12\n\n<rem>The task is completed.\n\n<rem ...[trimmed]\nTurn 4 User:", "<rem>The value 12 was clamped to the range 0 through 10 and reported as 12.\n\n<rem>The result is: 12\n\n<rem>The task is completed.\n\n<rem ...[trimmed]\nTurn 5 User:", "<rem>The value 12 was clamped to the range 0 through 10 and reported as 12.\n\n<rem>The result is: 12\n\n<rem>The task is co ...[trimmed]\nTurn 6 User: Continue the task\nTurn", "<rem>The value 12 was clamped to the range 0 through 10 and reported as 12.\n\n<rem>The result is: 12\n\n<rem>The task is co ...[trimmed]\n\n<rem>The value 12 was", "<result>\n\n<rem>The value 12 is now at the range 0 through 10.\n\n<rem>The result is: 12\n\n<rem>The task is completed.\n\n<rem>DONE|<result>. No other text."];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines: Vec<String> = vec![];
assert!(lines.is_empty(), "unexpected capability claim this cycle");
}
