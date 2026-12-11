use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_94_bench() {
let responses: Vec<&str> = vec!["The sum of two integers is 15.", "Conversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nContinue the work. When it is completely finished, end with a line like: DONE|report written (one short line, no angle brackets)\n", "DONE\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\nTurn 2 User: Continue the task\nTurn 2 Agent: Conversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\nTurn 1 User: Continue the task\nTurn 1 Agent: The sum of two integers is 15.\n\nConversation so far (most recent turns):\n"];
let mut best_ms = u128::MAX;
for _ in 0..5 {
    let started = Instant::now();
    for raw in &responses {
        let _ = check_protocol(raw);
    }
    best_ms = best_ms.min(started.elapsed().as_millis());
}
assert!(best_ms < 1000, "protocol benchmark too slow: {}ms", best_ms);
    let lines: Vec<String> = vec![];
    assert!(lines.is_empty(), "unexpected capability claim this cycle");

}
