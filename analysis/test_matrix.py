"""Strict-vs-routed classification tests for analysis/matrix.py.

A scaffold completion is strict only when its completing tool_call had
arg_source="model"; a task-filled completing call (arg_source="task")
makes it routed.  Classification must follow the completing call, not
merely the tag: one tag can carry a task-filled attempt and a later
model-sourced attempt for the same task.
"""
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "matrix", Path(__file__).with_name("matrix.py"))
MATRIX = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MATRIX)


def tool_call(seq, tag, arg_source):
    return {"seq": seq, "kind": "tool_call",
            "payload": {"tag": tag, "arg_source": arg_source, "ok": True}}


def completed(seq, tag, task):
    return {"seq": seq, "kind": "task_completed",
            "payload": {"tag": tag, "task_id": task,
                        "completion_source": "model_tool_call"}}


def load(records):
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "events.jsonl"
        path.write_text("".join(json.dumps(r) + "\n" for r in records),
                        encoding="utf-8")
        return MATRIX.load_events(path)


class StrictClassificationTest(unittest.TestCase):
    def test_model_completion_after_task_filled_same_tag_is_strict(self):
        events, routed = load([
            tool_call(1, "hint-alpha", "task"),
            completed(2, "hint-alpha", "alpha"),
            tool_call(3, "hint-alpha", "model"),
            completed(4, "hint-alpha", "alpha"),
        ])
        cell = MATRIX.cell(events, ("hint-",),
                           accept=("model_tool_call",), task_filled=routed)
        self.assertEqual(cell["completed"], ["alpha"])
        self.assertEqual(cell["strict"], ["alpha"])

    def test_task_filled_completing_call_is_not_strict(self):
        events, routed = load([
            tool_call(1, "hint-beta", "model"),
            completed(2, "hint-beta", "beta"),
            tool_call(3, "hint-beta", "task"),
            completed(4, "hint-beta", "beta"),
        ])
        cell = MATRIX.cell(events, ("hint-",),
                           accept=("model_tool_call",), task_filled=routed)
        self.assertEqual(cell["completed"], ["beta"])
        self.assertEqual(cell["strict"], [])

    def test_table_star_only_on_routed_latest_completion(self):
        events, routed = load([
            tool_call(1, "hint-alpha", "task"),
            completed(2, "hint-alpha", "alpha"),
            tool_call(3, "hint-alpha", "model"),
            completed(4, "hint-alpha", "alpha"),
            tool_call(5, "hint-beta", "task"),
            completed(6, "hint-beta", "beta"),
        ])
        scaffold = MATRIX.cell(events, ("hint-",),
                               accept=("model_tool_call",),
                               task_filled=routed)
        empty = MATRIX.cell([], ("hint-",), accept=("model_tool_call",))
        matrix = {"smollm_plain": empty, "smollm_scaffold": scaffold,
                  "qwen_plain": empty, "qwen_scaffold": empty}
        rows = MATRIX.table_body(matrix, ["alpha", "beta"], routed)
        self.assertIn("alpha & - & T &", rows)
        self.assertIn("beta & - & T$^{*}$ &", rows)


class WilsonIntervalTest(unittest.TestCase):
    def test_zero_tasks_gives_the_full_range_not_a_crash(self):
        self.assertEqual(MATRIX.wilson_interval(0, 0), "[0.000, 1.000]")


if __name__ == "__main__":
    unittest.main()
