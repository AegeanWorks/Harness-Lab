import json, os, subprocess
base = [
    ("add", "fn(a: i64, b: i64) -> i64", "a + b"),
    ("format_result", "fn(label: &str, value: i64) -> String", 'format!("{label}={value}")'),
    ("filter_evens", "fn(xs: &[i64]) -> Vec<i64>", "xs.iter().copied().filter(|n| n % 2 == 0).collect()"),
    ("uppercase", "fn(s: &str) -> String", "s.to_uppercase()"),
    ("max_of_two", "fn(a: i64, b: i64) -> i64", "if a > b { a } else { b }"),
]
evolved = [
    ("report_add", "fn(label: &str, a: i64, b: i64) -> String", 'format!("{}={}", label, a + b)'),
    ("finalize_labelled_answer", "fn(label: &str, value: i64) -> String", 'format!("answer: {}", format_result(label, value))'),
]
for dirname, specs in (("heldout-before", base), ("heldout-after", base + evolved)):
    path = os.path.join("lab", dirname)
    os.makedirs(path, exist_ok=True)
    with open("lab/heldout-tasks.txt", encoding="utf-8") as source:
        contents = source.read()
    with open(os.path.join(path, "tasks.txt"), "w", encoding="utf-8") as out:
        out.write(contents)
    names = [s[0] for s in specs]
    event = {"seq": 1, "ts_ms": 1, "round": 1, "kind": "functions_added", "model": "seed", "payload": {
        "added": names,
        "signature": [s[1] for s in specs],
        "body": [s[2] for s in specs],
        "available_after": names,
    }}
    with open(os.path.join(path, "events.jsonl"), "w", encoding="utf-8") as out:
        out.write(json.dumps(event, separators=(",", ":")) + "\n")
    print(dirname, len(names))
