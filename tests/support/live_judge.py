"""Pure live judge agent process for autopilot --judge-command.

Reads one cold-start review brief from stdin and emits harness protocol lines
on stdout. The review is a function of the brief alone: verdict comes from the
reported answer, and the capability comes from a DEFECT line inside the brief
or from what the inventory lacks. No log file, environment or pre-staged file
is read.
"""

import hashlib
import re
import sys

CANDIDATES = [
    ("sum_pair", "fn(a: i64, b: i64) -> i64", "a + b", "add two integers with an explicit pair contract"),
    ("label_result", "fn(label: &str, value: i64) -> String", "format!(\"{}: {}\", label, value)", "label a numeric result"),
    ("square_value", "fn(x: i64) -> i64", "x * x", "square a single integer"),
    ("double_value", "fn(x: i64) -> i64", "x * 2", "double a single integer"),
    ("abs_value", "fn(x: i64) -> i64", "if x < 0 { -x } else { x }", "absolute value of an integer"),
    ("count_chars", "fn(s: &str) -> usize", "s.chars().count()", "count characters in a string"),
]

KNOWN_CONTRACTS = {
    "max_of_two": ("fn(a: i64, b: i64) -> i64", "if a > b { a } else { b }", "larger of two integers"),
    "filter_evens": ("fn(xs: &[i64]) -> Vec<i64>", "xs.iter().copied().filter(|n| n % 2 == 0).collect()", "keep even numbers"),
    "uppercase": ("fn(s: &str) -> String", "s.to_uppercase()", "uppercase a string"),
}


def field(prompt, key):
    match = re.search(key + r":\s*([^\n]+)", prompt)
    return match.group(1).strip() if match else ""


def defect_capability(prompt, inventory):
    """Derive a capability from a DEFECT line carried in the brief."""
    for line in prompt.splitlines():
        if not line.strip().startswith("DEFECT|"):
            continue
        observed = line.split("|")[1] if len(line.split("|")) > 1 else ""
        normalized = re.sub(r"[^a-z0-9]+", " ", str(observed).lower()).strip()
        for known in KNOWN_CONTRACTS:
            if known not in inventory and normalized.startswith(known.replace("_", " ")):
                signature, body, why = KNOWN_CONTRACTS[known]
                return known, signature, body, why
        if (normalized.startswith("echoed task") or "answer echoed" in normalized) and "labelled_answer" not in inventory:
            return ("labelled_answer", "fn(value: i64) -> String",
                    'format!("answer: {}", value)',
                    "give a labelled answer instead of echoing the task")
    return None


def next_capability(inventory):
    """Return the next real contract the inventory lacks, or None.
    Never manufacture a hash-named stub just to show growth."""
    for name, signature, body, why in CANDIDATES:
        if name not in inventory:
            return name, signature, body, why
    return None


def main():
    prompt = sys.stdin.read()
    inventory = {name.strip() for name in field(prompt, "Harness inventory").split(",") if name.strip()}
    task = field(prompt, "Task")
    answer = prompt.split("Agent answer:", 1)[-1].split("Evidence-backed draft", 1)[0].strip()
    labelled = bool(re.search(r"(?i)(sum|result|answer)\s*[=:]\s*\d+", answer))
    verdict = "accept" if labelled else "revise"
    reason = ("reported answer carries a labelled numeric result" if labelled
              else "answer lacks a labelled result; harness needs a result helper")
    score = 8 if labelled else 6
    choice = defect_capability(prompt, inventory) or next_capability(inventory)
    seed = int(hashlib.sha1((task + "|" + ",".join(sorted(inventory))).encode()).hexdigest()[:2], 16)
    score = max(0, min(10, score - (seed % 2)))
    review = (
        "VERDICT|%s|%s\n"
        "SCORE|%d|%s\n"
        "CONFIDENCE|85\n" % (verdict, reason, score, reason)
    )
    if choice:
        review += "NEED|%s|%s|%s|%s\n" % choice
    review += "EVIDENCE|task_step.raw\n"
    sys.stdout.write(review)


if __name__ == "__main__":
    main()
