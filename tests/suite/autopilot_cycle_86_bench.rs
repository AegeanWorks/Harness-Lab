use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_86_bench() {
let responses: Vec<&str> = vec!["\"You are a helpful AI assistant named SmolLM, trained by Hugging Face", "DONE", "\"The number 2 is 3 times smaller than the number 3.\"", "\"The number 2 is 3 times smaller than the number 3. The result is 3 times smaller.\"", "Turn 2 User: Continue the task\nTurn 2 Agent: \"The number 2 is 3 times smaller than the number 3.\"\nTurn 3 User: Continue the task\nTurn 3 Agent: \"The number 2 is 3 times smaller than the number 3. The result is 3 times smaller.\"\n\nTurn 4 User: Continue the task\nTurn 4 Agent: \"The number 2 is 3 times smaller than the number 3. The result is 3 times smaller.\"\n\nComplete the task. When it is completely finished, reply with DONE|<short summary>"];
let mut best_ms = u128::MAX;
for _ in 0..5 {
    let started = Instant::now();
    for raw in &responses {
        let _ = check_protocol(raw);
    }
    best_ms = best_ms.min(started.elapsed().as_millis());
}
assert!(best_ms < 1000, "protocol benchmark too slow: {}ms", best_ms);
    let lines: Vec<String> = vec!["{\"kind\":\"functions_added\",\"payload\":{\"added\":[\"formatter\"]}}".to_string()];
assert!(harness_lab::analyze::capability_declared(&lines, "formatter"), "capability not logged");
}
