"""Recompute the 2x2 scaffold/capability matrix from the lab audit log.

Each cell is built from the task_completed events of one experimental
condition.  A task counts once per cell, with its latest logged outcome.
Plain cells count only ``model_done`` completions (the worker answered by
itself).  A scaffold cell counts ``model_tool_call`` completions, reported two
ways: *routed* (the worker named a tool; the harness may fill a missing
argument from the task's own contract) and *strict* (the completing call's
arguments came from the worker, ``arg_source=model``).  A task-filled call is
recorded in the log as ``arg_source=task`` on its ``tool_call`` event.
``verifier_fallback`` is the harness answering and never counts.

Run from the repository root:
    python analysis/matrix.py            # prints the stats JSON
    python analysis/matrix.py --table    # prints the per-task table body
    python analysis/matrix.py --write    # also writes analysis-stats.json
"""
from __future__ import annotations

import argparse
import json
import math
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EVENTS = ROOT / "lab" / "events.jsonl"
WAVES = ROOT / "lab" / "waves.md"

SMOLLM_PLAIN_TAGS = ("plain2-", "plain3-")
SMOLLM_SCAFFOLD_TAGS = ("hint-", "hint2-", "more-", "more2-", "reason-")
SMOLLM_SCAFFOLD_EXTRA = ("cycle1-1720-1796105446777",)

SYMBOLS = {
    "model_done": "W",
    "model_tool_call": "T",
    "verifier_fallback": "F",
}


def tag_of(payload: dict) -> str:
    return str(payload.get("tag") or "")


def source(record: dict) -> str:
    return str((record.get("payload") or {}).get("completion_source") or "")


def load_events(path: Path) -> tuple:
    events = []
    # Routed completions, keyed by completion seq: a completion is routed
    # when the last tool_call under its tag had arg_source="task".
    routed_seqs = set()
    last_source_by_tag = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        record = json.loads(line)
        payload = record.get("payload") or {}
        if record.get("kind") == "tool_call":
            last_source_by_tag[tag_of(payload)] = payload.get("arg_source")
        if record.get("kind") == "task_completed":
            if last_source_by_tag.get(tag_of(payload)) == "task":
                routed_seqs.add(int(record.get("seq", 0)))
            events.append(record)
    return events, routed_seqs


def latest_per_task(events: list) -> dict:
    latest = {}
    for record in events:
        payload = record.get("payload") or {}
        task = str(payload.get("task_id") or "")
        if not task:
            continue
        previous = latest.get(task)
        if previous is None or int(record.get("seq", 0)) > int(previous.get("seq", 0)):
            latest[task] = record
    return latest


def select(events: list, tags: tuple, extra_tags: tuple = ()) -> list:
    return [
        record for record in events
        if tag_of(record.get("payload") or {}).startswith(tags)
        or tag_of(record.get("payload") or {}) in extra_tags
    ]


def cell(events: list, tags: tuple, extra_tags: tuple = (),
         accept=("model_done",), task_filled=()) -> dict:
    latest = latest_per_task(select(events, tags, extra_tags))
    completed = sorted(
        task for task, record in latest.items() if source(record) in accept)
    strict = sorted(
        task for task in completed
        if int(latest[task].get("seq", 0)) not in task_filled)
    return {
        "tasks": sorted(latest),
        "completed": completed,
        "strict": strict,
        "sources": {task: source(record) for task, record in latest.items()},
        "tags": {task: tag_of(record.get("payload") or {})
                 for task, record in latest.items()},
        "seqs": {task: int(record.get("seq", 0))
                 for task, record in latest.items()},
        "score": f"{len(completed)}/{len(latest)}",
        "strict_score": f"{len(strict)}/{len(latest)}",
    }


def wilson_interval(k: int, n: int, z: float = 1.96) -> str:
    """Three-decimal 95% Wilson score interval for k successes out of n."""
    if n == 0:
        return "[0.000, 1.000]"
    p = k / n
    denom = 1 + z * z / n
    centre = (p + z * z / (2 * n)) / denom
    half = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / denom
    return f"[{max(0.0, centre - half):.3f}, {min(1.0, centre + half):.3f}]"


def table_body(matrix: dict, suite: list, task_filled=()) -> str:
    rows = ["task & SmolLM2-135M plain & SmolLM2-135M scaffold & "
            "Qwen2.5-0.5B plain & Qwen2.5-0.5B scaffold \\\\", "\\midrule"]
    columns = ("smollm_plain", "smollm_scaffold", "qwen_plain", "qwen_scaffold")
    for task in suite:
        cells = []
        for column in columns:
            outcome = matrix[column]["sources"].get(task)
            symbol = SYMBOLS.get(outcome, "-")
            if (outcome == "model_tool_call"
                    and matrix[column]["seqs"].get(task) in task_filled):
                symbol = "T$^{*}$"
            cells.append(symbol)
        rows.append(" & ".join([task] + cells) + " \\\\")
    return "\n".join(rows)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--table", action="store_true")
    parser.add_argument("--events", type=Path, default=EVENTS)
    parser.add_argument("--waves", type=Path, default=WAVES)
    parser.add_argument("--out", type=Path, default=Path("analysis-stats.json"))
    args = parser.parse_args()

    if not args.events.is_file():
        raise SystemExit(
            f"Why: audit log not found: {args.events}\n"
            "Fix: run from the repository root, or pass --events")

    events, task_filled = load_events(args.events)
    matrix = {
        "smollm_plain": cell(events, SMOLLM_PLAIN_TAGS, accept=("model_done",)),
        "smollm_scaffold": cell(
            events, SMOLLM_SCAFFOLD_TAGS, SMOLLM_SCAFFOLD_EXTRA,
            accept=("model_tool_call",), task_filled=task_filled),
        "qwen_plain": cell(events, ("qwen-",), accept=("model_done",)),
        "qwen_scaffold": cell(events, ("qwenhint-",),
                              accept=("model_tool_call",),
                              task_filled=task_filled),
    }

    # Comparable cells: every cell is scored on the same 18-task suite, defined
    # as the tasks the Qwen scaffold cell attempted.  The probe task sum-pair
    # ran in the plain cells but is not part of the held-out suite; its
    # no-scaffold success is reported separately so the journal's probe-inclusive
    # accounting can be reconciled.
    suite = sorted(matrix["qwen_scaffold"]["tasks"])
    for name, entry in matrix.items():
        routed = [task for task in entry["completed"] if task in suite]
        strict = [task for task in entry["strict"] if task in suite]
        entry["suite_completed"] = sorted(routed)
        entry["suite_score"] = f"{len(routed)}/{len(suite)}"
        entry["suite_strict"] = sorted(strict)
        entry["suite_strict_score"] = f"{len(strict)}/{len(suite)}"
        entry["ci95"] = wilson_interval(len(strict), len(suite))

    # First-attempt strict score for the 135M scaffold cell: the earliest
    # logged outcome for each suite task.
    first = {}
    for record in sorted(select(events, SMOLLM_SCAFFOLD_TAGS,
                                SMOLLM_SCAFFOLD_EXTRA), key=lambda r: int(r.get("seq", 0))):
        task = str((record.get("payload") or {}).get("task_id") or "")
        if task and task not in first:
            first[task] = record
    first_strict = sorted(
        task for task, record in first.items()
        if task in suite and source(record) == "model_tool_call"
        and int(record.get("seq", 0)) not in task_filled)

    probes = [
        record for record in events
        if str((record.get("payload") or {}).get("task_id")) == "sum-pair"
        and record.get("model") == "llama"
        and source(record) == "model_done"
        and "hint" not in tag_of(record.get("payload") or {})
    ]
    probe_done = bool(probes)
    probe_seq = max(int(record.get("seq", 0)) for record in probes) if probes else None

    wave_entries = 0
    if args.waves.is_file():
        wave_text = args.waves.read_text(encoding="utf-8")
        wave_entries = len(re.findall(r"^## Wave \d+", wave_text, flags=re.MULTILINE))
    lines = len(args.events.read_text(encoding="utf-8").splitlines())

    stats = {
        "schema": 2,
        "source": str(args.events),
        "scoring_rule": (
            "task_completed events; one score per task per cell using the "
            "latest logged outcome; plain cells count model_done; scaffold "
            "cells report routed (model_tool_call) and strict "
            "(model_tool_call whose arguments came from the worker, "
            "arg_source=model); verifier_fallback never counts"),
        "smollm_plain": len(matrix["smollm_plain"]["suite_strict"]),
        "smollm_scaffold": len(matrix["smollm_scaffold"]["suite_strict"]),
        "qwen_plain": len(matrix["qwen_plain"]["suite_strict"]),
        "qwen_scaffold": len(matrix["qwen_scaffold"]["suite_strict"]),
        "smollm_scaffold_routed": len(matrix["smollm_scaffold"]["suite_completed"]),
        "qwen_scaffold_routed": len(matrix["qwen_scaffold"]["suite_completed"]),
        "smollm_scaffold_first_attempt_strict": len(first_strict),
        "probe_sum_pair_unassisted": probe_done,
        "probe_seq": probe_seq,
        "suite_tasks": len(suite),
        "events_logged": lines,
        "wave_entries": wave_entries,
        "matrix": matrix,
        "reported": {
            "smollm_plain": matrix["smollm_plain"]["suite_strict_score"],
            "smollm_scaffold": matrix["smollm_scaffold"]["suite_strict_score"],
            "qwen_plain": matrix["qwen_plain"]["suite_strict_score"],
            "qwen_scaffold": matrix["qwen_scaffold"]["suite_strict_score"],
            "smollm_scaffold_routed": matrix["smollm_scaffold"]["suite_score"],
            "qwen_scaffold_routed": matrix["qwen_scaffold"]["suite_score"],
            "smollm_scaffold_first_attempt_strict":
                f"{len(first_strict)}/{len(suite)}",
            "smollm_plain_ci95": matrix["smollm_plain"]["ci95"],
            "smollm_scaffold_ci95": matrix["smollm_scaffold"]["ci95"],
            "qwen_plain_ci95": matrix["qwen_plain"]["ci95"],
            "qwen_scaffold_ci95": matrix["qwen_scaffold"]["ci95"],
            "suite_tasks": str(len(suite)),
            "events_logged": str(lines),
            "wave_entries": str(wave_entries),
        },
    }
    text = json.dumps(stats, indent=2, sort_keys=True) + "\n"
    if args.table:
        print(table_body(matrix, suite, task_filled))
    else:
        print(text)
    if args.write:
        args.out.write_text(text, encoding="utf-8")
        print(f"wrote {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
