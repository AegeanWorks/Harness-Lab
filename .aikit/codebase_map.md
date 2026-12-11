# Codebase Map & Symbol Catalog 🗺️

> **AUTO-GENERATED & VERIFIED BY `aikit update-kb`**
> This document catalogues source modules, types, and exported functions. See Map Coverage for any stack it does not index.

---

## 📊 Codebase Metrics
- **Total Python Modules**: `9`
- **Total Rust Modules**: `50`
- **Total Python Classes**: `5`
- **Total Python Top-Level Functions**: `18`
- **Total Python Class Methods**: `10`
- **Total Python Source Lines**: `666`
- **Total Rust Types**: `107`
- **Total Rust Public Functions**: `297`
- **Total Rust Source Lines**: `27676`

## 🧭 Map Coverage
- **Indexed**: python (`9` module(s)), rust (`50` module(s))
- **Not indexed by this map**: none (all source languages are indexed)

---

## 📦 Modules & Exported Symbols

### [`analysis/matrix.py`](analysis/matrix.py)
> *Recompute the 2x2 scaffold/capability matrix from the lab audit log.*

**Size**: `262` lines

**Functions:**
- `def tag_of(payload)`
- `def source(record)`
- `def load_events(path)`
- `def latest_per_task(events)`
- `def select(events, tags, extra_tags)`
- `def cell(events, tags, extra_tags, accept, task_filled)`
- `def wilson_interval(k, n, z)` - *Three-decimal 95% Wilson score interval for k successes out of n.*
- `def table_body(matrix, suite, task_filled)`
- `def main()`

---

### [`analysis/test_matrix.py`](analysis/test_matrix.py)
> *Strict-vs-routed classification tests for analysis/matrix.py.*

**Size**: `91` lines

**Classes:**
- `class StrictClassificationTest`
  - Method `.test_model_completion_after_task_filled_same_tag_is_strict()`
  - Method `.test_task_filled_completing_call_is_not_strict()`
  - Method `.test_table_star_only_on_routed_latest_completion()`
- `class WilsonIntervalTest`
  - Method `.test_zero_tasks_gives_the_full_range_not_a_crash()`

**Functions:**
- `def tool_call(seq, tag, arg_source)`
- `def completed(seq, tag, task)`
- `def load(records)`

---

### [`tests/support/judge.py`](tests/support/judge.py)
> *Tiny external-agent stand-in: read a review prompt, emit protocol lines.*

**Size**: `8` lines

---

### [`tests/support/judge_bridge.py`](tests/support/judge_bridge.py)
> *File-backed bridge for --judge-command.*

**Size**: `53` lines

**Functions:**
- `def read_lines(path)`
- `def main()`

---

### [`tests/support/live_judge.py`](tests/support/live_judge.py)
> *Pure live judge agent process for autopilot --judge-command.*

**Size**: `87` lines

**Functions:**
- `def field(prompt, key)`
- `def defect_capability(prompt, inventory)` - *Derive a capability from a DEFECT line carried in the brief.*
- `def next_capability(inventory)` - *Return the next real contract the inventory lacks, or None.*
- `def main()`

---

### [`tests/support/local_model_server.py`](tests/support/local_model_server.py)
> *Minimal OpenAI-compatible server for a locally downloaded transformers model.*

**Size**: `72` lines

**Classes:**
- `class Handler`
  - Method `.do_POST()`
  - Method `.do_GET()`
  - Method `.log_message(*_args)`

---

### [`tests/support/mock_server.py`](tests/support/mock_server.py)
> *Local Ollama-shaped stand-in for live harness-lab demonstrations.*

**Size**: `69` lines

**Classes:**
- `class Handler`
  - Method `.do_POST()`
  - Method `.log_message(*_args)`

---

### [`tests/support/model_budget.py`](tests/support/model_budget.py)
**Size**: `1` lines

---

### [`tests/support/test_model_budget.py`](tests/support/test_model_budget.py)
**Size**: `23` lines

**Classes:**
- `class ModelBudget`
  - Method `.test_canonical_declaration_fits_the_generation_budget()`

---

## 🦀 Rust Modules

### `lab/before-src/lab/generated_functions.rs` (6 lines)
- **Functions**: `add`

### `lab/before-src/src/analyze.rs` (1224 lines)
> Turn the raw audit log into before/after evidence and cross-model findings.
- **Types**: `RoundAnalysis`, `ModelAnalysis`, `AiEntry`, `AutopilotCycle`, `SelfTest`, `Analysis`, `AiAnalysis`
- **Functions**: `analyze`, `repeated_review_count`, `completion_source_counts`, `completion_metrics`, `missing_judge_blocks`, `previous_cycle_for_stagnation`, `fresh_cycle_line`, `cycle_in_session`, `repeated_wave`, `parse_ai_analysis`, `parse_score`, `render`, `capability_evidence_lines`, `capability_declared`, `review_or_draft`, `draft_review`, `repeated_defect_pairs`

### `lab/before-src/src/answer.rs` (347 lines)
> PURE helpers for extracting a structured final result from an unstructured
- **Functions**: `clean_answer`, `extract_result`, `model_stall_answer`, `self_reported_result`, `completion_source`, `is_substantive_summary`, `has_result`, `needs_repair`, `recover_summary`

### `lab/before-src/src/bench.rs` (1044 lines)
> PURE benchmark analysis. All inputs are log lines; no I/O, no clock.
- **Types**: `Arm`, `Verdict`, `Comparison`, `BenchmarkReport`
- **Functions**: `median`, `from_rounds`, `to_json`, `compare_arms`, `summarize`, `before_after`, `to_json`, `render_table`, `render_article`, `needs_remasure`, `trend_summary`

### `lab/before-src/src/bin/compile_check.rs` (379 lines)
> Compile-check the harness inventory recovered from the audit log.

### `lab/before-src/src/core.rs` (567 lines)
> FUNCTIONAL CORE — pure decisions only.
- **Types**: `EventDraft`, `CoreError`, `Failure`, `ProbeInput`, `ProbePlan`, `FinishInput`, `RoundPlan`
- **Functions**: `message`, `payload`, `revision_is_committed`, `echoes_task`, `probe_round`, `finish_round`

### `lab/before-src/src/defaults.rs` (54 lines)
> Zero-friction defaults: the local model and the agent-as-judge bridge.
- **Functions**: `value_or`, `endpoint`, `api`, `models`, `task`

### `lab/before-src/src/events.rs` (350 lines)
> Append-only, durable JSONL audit log.
- **Types**: `Value`, `Event`, `EventLog`
- **Functions**: `to_json`, `escape`, `extract_num`, `extract_str`, `extract_list`, `to_json`, `open`, `append`, `seq`, `read_lines`

### `lab/before-src/src/harness.rs` (933 lines)
> The harness side: a registry of the functions currently available to an
- **Types**: `FunctionSpec`, `FunctionRegistry`
- **Functions**: `new`, `insert`, `from_need`, `get`, `names`, `snapshot`, `len`, `is_empty`, `compile_gate_args`, `verifiable_capabilities`, `withdrawals_on_compile_failure`, `new_capabilities`, `removal_candidates`, `apply_removals`, `count_task_completed`, `evidence_supported`, `compose_from_repeated_defect`, `conformance_errors`, `contract_for`, `compose_from_failure`, `render_signature`, `render_module`

### `lab/before-src/src/http.rs` (283 lines)
> IMPERATIVE SHELL: real HTTP model adapter. Standard library only.
- **Types**: `Api`, `HttpAdapter`
- **Functions**: `new`

### `lab/before-src/src/json.rs` (196 lines)
> PURE minimal JSON string helpers for model responses. No dependencies,
- **Functions**: `escape`, `string_field`, `string_fields`, `number_field`

### `lab/before-src/src/judge.rs` (213 lines)
> IMPERATIVE SHELL: pluggable judges. A judge is the function an external
- **Types**: `LiteralJudge`, `FileJudge`, `CommandJudge`, `StdinJudge`, `StdioAgentJudge`, `StdioAgentAnswerer`
- **Functions**: `new`, `new`, `new`

### `lab/before-src/src/lib.rs` (26 lines)
> Core of the evolving harness test bed.

### `lab/before-src/src/main.rs` (2622 lines)
> CLI for the evolving harness test bed.

### `lab/before-src/src/model.rs` (134 lines)
> Pluggable model boundary. A "docked" local model implements [`ModelAdapter`];
- **Types**: `TaskBrief`, `ModelResponse`, `ModelAdapter`, `ScriptedAdapter`
- **Functions**: `plain`, `scripted`, `new`, `remaining`

### `lab/before-src/src/needs.rs` (580 lines)
> The tiny wire protocol a probed model uses to declare a needed function.
- **Types**: `DeclaredNeed`, `ProtocolCheck`
- **Functions**: `well_formed_need`, `parse_needs`, `is_finished`, `parse_tool_calls`, `ask_question`, `check_protocol`, `should_retry_protocol`, `adherence`, `no_progress`, `balance_budget`, `mitigate_token_risk`, `false_completion`

### `lab/before-src/src/ports.rs` (66 lines)
> Extendability seams. The round driver depends only on these traits, so a
- **Types**: `EvidenceSink`, `FunctionSynthesizer`, `Judge`, `Answerer`, `DefaultSynthesizer`

### `lab/before-src/src/prompt.rs` (486 lines)
> PURE prompt construction. An agent must see the task and the current
- **Functions**: `build_prompt`, `build_blind_prompt`, `build_analysis_prompt`, `build_analysis_prompt_with_draft`, `build_cold_start_review`, `build_malformed_retry_prompt`, `build_retry_prompt`, `build_recovery_prompt`, `build_short_answer_prompt`, `build_continue_prompt`, `build_answer_prompt`, `cap_prompt`, `adapt_budget`, `apply_defect_fixes`

### `lab/before-src/src/quality.rs` (198 lines)
> Shell-side quality gate: every named function added to `src/` must be
- **Functions**: `orphaned_tests`, `untested_functions`, `lock_available`

### `lab/before-src/src/revision.rs` (112 lines)
> Shell helper: a stable fingerprint of the harness source and its git
- **Functions**: `commit`, `current`

### `lab/before-src/src/round.rs` (409 lines)
> IMPERATIVE SHELL for one round.
- **Types**: `RoundOutcome`
- **Functions**: `summary`, `run_round`

### `lab/before-src/src/state.rs` (170 lines)
> Explicit state machine for a round's lifecycle.
- **Types**: `Phase`, `Signal`, `InvalidTransition`, `RoundMachine`, `BlindPhase`, `BlindSignal`, `BlindError`
- **Functions**: `transition`, `new`, `advance`, `blind_transition`

### `lab/before-src/src/tasks.rs` (120 lines)
> Concrete task briefs handed to each model under test.
- **Types**: `Task`
- **Functions**: `expected_answer`, `parse_tasks`, `builtin_tasks`

### `lab/before-src/src/verify.rs` (163 lines)
> Pure helpers for checking generated functions against task sample answers.
- **Types**: `CallCheck`
- **Functions**: `parse_check`, `render_runner`

### `lab/generated_functions.rs` (6 lines)
- **Functions**: `add`

### `src/analyze.rs` (2574 lines)
> Turn the raw audit log into before/after evidence and cross-model findings.
- **Types**: `RoundAnalysis`, `ModelAnalysis`, `AiEntry`, `AutopilotCycle`, `SelfTest`, `Analysis`, `AiAnalysis`, `JudgeRelation`
- **Functions**: `analyze`, `repeated_review_count`, `completion_source_counts`, `completion_metrics`, `missing_judge_blocks`, `previous_cycle_for_stagnation`, `fresh_cycle_line`, `cycle_in_session`, `repeated_wave`, `parse_ai_analysis`, `parse_score`, `review_verdict_usable`, `render`, `capability_evidence_lines`, `logged_capability_evidence`, `capability_declared`, `judge_event_kind`, `judge_relation`, `verdict_from_review`, `max_round`, `review_for_tag`, `review_or_draft`, `draft_review`, `repeated_defect_pairs`

### `src/answer.rs` (508 lines)
> PURE helpers for extracting a structured final result from an unstructured
- **Functions**: `clean_answer`, `extract_result`, `model_stall_answer`, `self_reported_result`, `completion_source`, `is_substantive_summary`, `has_result`, `needs_repair`, `recover_summary`

### `src/bench.rs` (3588 lines)
> PURE benchmark analysis. All inputs are log lines; no I/O, no clock.
- **Types**: `Arm`, `Verdict`, `Comparison`, `BenchmarkReport`
- **Functions**: `quantile`, `iqr`, `median`, `is_fixture_model`, `from_rounds`, `to_json`, `timing_is_measured`, `compare_arms`, `summarize`, `before_after`, `to_json`, `render_table`, `render_article`, `needs_remasure`, `trend_summary`

### `src/bin/compile_check.rs` (365 lines)
> Compile-check the harness inventory recovered from the audit log.

### `src/core.rs` (567 lines)
> FUNCTIONAL CORE — pure decisions only.
- **Types**: `EventDraft`, `CoreError`, `Failure`, `ProbeInput`, `ProbePlan`, `FinishInput`, `RoundPlan`
- **Functions**: `message`, `payload`, `revision_is_committed`, `echoes_task`, `probe_round`, `finish_round`

### `src/defaults.rs` (68 lines)
> Zero-friction defaults: the local model and the agent-as-judge bridge.
- **Functions**: `value_or`, `forwarded_timeout`, `endpoint`, `api`, `models`, `task`

### `src/events.rs` (378 lines)
> Append-only, durable JSONL audit log.
- **Types**: `Value`, `Event`, `EventLog`
- **Functions**: `to_json`, `escape`, `extract_num`, `extract_str`, `extract_list`, `to_json`, `open`, `append`, `seq`, `read_lines`

### `src/harness.rs` (1154 lines)
> The harness side: a registry of the functions currently available to an
- **Types**: `FunctionSpec`, `FunctionRegistry`
- **Functions**: `new`, `insert`, `from_need`, `get`, `names`, `snapshot`, `len`, `is_empty`, `compile_gate_args`, `verifiable_capabilities`, `withdrawals_on_compile_failure`, `new_capabilities`, `removal_candidates`, `apply_removals`, `count_task_completed`, `evidence_supported`, `compose_from_repeated_defect`, `conforming_additions`, `signature_declared_name`, `conformance_errors`, `contract_for`, `compose_from_failure`, `render_signature`, `render_module`

### `src/http.rs` (283 lines)
> IMPERATIVE SHELL: real HTTP model adapter. Standard library only.
- **Types**: `Api`, `HttpAdapter`
- **Functions**: `new`

### `src/json.rs` (196 lines)
> PURE minimal JSON string helpers for model responses. No dependencies,
- **Functions**: `escape`, `string_field`, `string_fields`, `number_field`

### `src/judge.rs` (202 lines)
> IMPERATIVE SHELL: pluggable judges. A judge is the function an external
- **Types**: `LiteralJudge`, `FileJudge`, `CommandJudge`, `StdinJudge`, `StdioAgentJudge`, `StdioAgentAnswerer`
- **Functions**: `new`, `new`, `new`

### `src/lib.rs` (28 lines)
> Core of the evolving harness test bed.

### `src/main.rs` (3149 lines)
> CLI for the evolving harness test bed.

### `src/model.rs` (134 lines)
> Pluggable model boundary. A "docked" local model implements [`ModelAdapter`];
- **Types**: `TaskBrief`, `ModelResponse`, `ModelAdapter`, `ScriptedAdapter`
- **Functions**: `plain`, `scripted`, `new`, `remaining`

### `src/needs.rs` (787 lines)
> The tiny wire protocol a probed model uses to declare a needed function.
- **Types**: `DeclaredNeed`, `ProtocolCheck`
- **Functions**: `well_formed_need`, `parse_needs`, `is_finished`, `parse_tool_calls`, `ask_question`, `check_protocol`, `is_completion_signal`, `protocol_retry_line`, `should_retry_protocol`, `adherence`, `no_progress`, `balance_budget`, `mitigate_token_risk`, `false_completion`

### `src/ports.rs` (66 lines)
> Extendability seams. The round driver depends only on these traits, so a
- **Types**: `EvidenceSink`, `FunctionSynthesizer`, `Judge`, `Answerer`, `DefaultSynthesizer`

### `src/prompt.rs` (593 lines)
> PURE prompt construction. An agent must see the task and the current
- **Functions**: `build_prompt`, `build_blind_prompt`, `build_analysis_prompt`, `build_analysis_prompt_with_draft`, `build_cold_start_review`, `build_second_judge_prompt`, `build_malformed_retry_prompt`, `build_retry_prompt`, `build_recovery_prompt`, `build_short_answer_prompt`, `build_continue_prompt`, `build_answer_prompt`, `cap_prompt`, `adapt_budget`, `apply_defect_fixes`

### `src/quality.rs` (441 lines)
> Shell-side quality gate: every named function added to `src/` must be
- **Functions**: `orphaned_tests`, `untested_functions`, `lock_available`

### `src/revision.rs` (204 lines)
> Shell helper: a stable fingerprint of the harness source and its git
- **Functions**: `retryable_git_error`, `retry_delay_ms`, `commit`, `current`

### `src/round.rs` (407 lines)
> IMPERATIVE SHELL for one round.
- **Types**: `RoundOutcome`
- **Functions**: `summary`, `run_round`

### `src/state.rs` (170 lines)
> Explicit state machine for a round's lifecycle.
- **Types**: `Phase`, `Signal`, `InvalidTransition`, `RoundMachine`, `BlindPhase`, `BlindSignal`, `BlindError`
- **Functions**: `transition`, `new`, `advance`, `blind_transition`

### `src/tasks.rs` (137 lines)
> Concrete task briefs handed to each model under test.
- **Types**: `Task`
- **Functions**: `expected_answer`, `parse_tasks`, `builtin_tasks`

### `src/tools.rs` (595 lines)
> Deterministic tool calls for small workers.
- **Types**: `Tool`
- **Functions**: `catalogue`, `task_call`, `parse_call`, `mentions_tool`, `call`

### `src/verify.rs` (263 lines)
> Pure helpers for checking generated functions against task sample answers.
- **Types**: `CallCheck`
- **Functions**: `parse_check`, `render_runner`, `ground_truth_verdict`, `answers_match`

### `src/wait.rs` (131 lines)
> Shell helper: wait for a child process with a hard bound.
- **Types**: `Bounded`
- **Functions**: `wait_with_output_bounded`
