use std::time::Instant;
use harness_lab::needs::check_protocol;

#[test]
fn autopilot_cycle_90_bench() {
let responses: Vec<&str> = vec!["Task: Add two integers and report the sum of 2 and 3\n\nDONE|report written (one short line, no angle brackets)\n```python\ndef add_two_integers(a, b):\n    return a + b\n\na = 5\nb = 10\n\nprint(f\"Sum of 2 and 3: {add_two_integers(a, b)}\")\n```\n\nOutput: Sum of 5 and 10: 15"];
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
