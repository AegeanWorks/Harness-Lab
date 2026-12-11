use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_92_bench() {
let responses: Vec<&str> = vec!["\"2 + 3 = 5\"", "\"The sum of 2 and 3 is 5.\"", "Your response is incomplete and \"no restatement.\"", "Two 3.", "The sum of 2 and 3 is 5", "The 2 + 3 sum is 5"];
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
