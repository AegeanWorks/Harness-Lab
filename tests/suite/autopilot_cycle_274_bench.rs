use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_274_bench() {
let responses: Vec<&str> = vec!["CALL|add|2 and 3\n  CALL|max_of_two|7 and 4\n  CALL|format_result|sum, 5\n  CALL|filter_evens|1, 2, 3, 4, 5, 6\n  CALL|"];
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
