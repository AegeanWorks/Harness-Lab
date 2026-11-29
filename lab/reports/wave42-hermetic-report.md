## Hermetic test report (subagent, 2026-11-29)

Root cause: generated tests read mutable lab/events.jsonl; log rotation breaks them.
Fix: capability_evidence_lines(names) in analyze.rs builds log-shaped snapshot lines; generated test embeds them as a Vec<String> literal.
Acceptance: cargo test --test generated_benchmarks_are_hermetic; no events.jsonl/read_lines in generated tests.
