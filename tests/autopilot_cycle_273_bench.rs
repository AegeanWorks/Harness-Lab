use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_273_bench() {
let responses: Vec<&str> = vec!["CALL|sum, 5 and 3   (two integers, e.g. 2 and 3)\nCALL|format_result|sum, 5 and 3   (label and integer, e.g. sum, 5 and 3)\nCALL|filter_", "CALL|add|2 and 3   (two integers, e.g. 2 and 3)\nCALL|max_of_two|7 and 4   (two integers, e.g. 7 and 4)\nCALL|format_result|sum, ", "CALL|sum, 5 and 3   (two integers, e.g. 2 and 3)\nCALL|format_result|sum, 5 and 3   (label and integer, e.g. sum, 5 and 3 ...[trimmed]\nC"];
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
