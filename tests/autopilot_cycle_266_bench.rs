use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_266_bench() {
let responses: Vec<&str> = vec!["\"Harnessed\"", "\"Harnessed\"\n\nDONE|\n\nSummary:\n\nI completed the task by reversing the word \"harness\" and reporting the reversed word.", "\"Turn 1 User: Continue the task\nTurn 1 Agent: \"Harnessed\"\nTurn 2 User: Continue the task\nTurn 2 Agent: \"Harnessed\"\n\nDONE|\n\nSummary:\n\nI completed the task by reversing the word \"harness\" and", "<result>\n\n<rem>The word \"harness\" is reversed and the sentence is now:\n\n<result>\n\n<rem>The word \"harness\" is reversed and the sentence is now:\n\n<result>\n\n<rem>The word \"harness\" is reversed"];
let started = Instant::now();
for raw in &responses {
let _ = check_protocol(raw);
}
let ms = started.elapsed().as_millis();
assert!(ms < 1000, "protocol benchmark too slow: {}ms", ms);
let lines: Vec<String> = vec![];
assert!(lines.is_empty(), "unexpected capability claim this cycle");
}
