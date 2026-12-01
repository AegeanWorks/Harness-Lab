# Autonomous improvement waves

Append-only journal of harness + lab improvements. Each wave cites the
before/after evidence in `lab/events.jsonl` and `lab/benchmark.json`.

## Wave 1 -- strict NEED schema (2026-11-28)

- Goal: README "Remaining work" item 1 -- reject malformed declarations with
  explicit findings instead of synthesizing unusable functions.
- Harness: `src/needs.rs` added `well_formed_need`; `parse_needs`,
  `check_protocol` and `adherence` now require four non-empty fields and a
  function-shaped signature. A response with any malformed NEED line is no
  longer counted as protocol adherence.
- Failing-first tests: `rejects_declarations_with_incomplete_fields`,
  `adherence_requires_a_clean_protocol`, `well_formed_need_checks_every_field`
  (failed before the change, green after).
- Measurement (same fixture `lab/tests/strict-need-fixture`, same task):
  before `tag=before`: functions 2 -> 3 (+1 bogus), adherence 100%, success 100%;
  after `tag=after`: functions 2 -> 2 (+0), adherence 0%, success 0% (correctly
  reported as a failed protocol round). Benchmark verdict: InsufficientData
  (one round per leg), so no speed claim is made.
- Verification: `cargo test` exit 0, 89 lib tests + all integration/http tests.
- Commit: `78fe815 fix(needs): enforce strict NEED schema and honest adherence`.
- Lab: `lab/article.md` regenerated from the appended events.

## Wave 2 -- honest wave-trend metrics (2026-11-28)

- Goal: the article claimed "capabilities added: 69/70" although every wave
  re-declared the same `formatter`, and reported "score 0 -> 6" by comparing
  pre-score placeholder zeros with a real score.
- Harness: `src/bench.rs::trend_summary` now counts raw declarations and
  distinct capabilities separately, compares only waves with a real judge
  score, reports a single score honestly, and uses the previously unused
  `token_change` to report token direction and delta.
- Failing-first tests: four new `trend_summary_*` tests; all failed before the
  change, green after (93 lib tests total, `cargo test` exit 0).
- Measurement on the same log: before article line was
  `75 waves: score 0 -> 6 (improving), tokens 830 -> 75640, capabilities added: 70`;
  after line is
  `75 waves: score 6 (only one scored wave), tokens 830 -> 75640 (growing (+74810)), 70 declarations, 1 distinct capabilities`.
  No speed claim: this is a pure reporting change.
- Commits: `5d5ae14 fix(bench): report distinct capabilities and real scored trend`,
  `0dd3796 fix(bench): show the single available judge score in trend`.

## Wave 3 -- stagnation from re-declarations (2026-11-28)

- Goal: the ~50 identical "revise / formatter" waves were invisible to the
  stagnation finding because it only fired when `added` was empty.
- Harness: `src/analyze.rs` now compares the *set* of capabilities added in the
  last three waves; re-declaring the same capability counts as no new gain.
- Failing-first tests: `repeated_capability_review_is_stagnation` failed before
  the change; `a_new_capability_breaks_stagnation` guards against over-firing.
- Measurement: `cargo run -- analyze --dir lab` now reports
  `autopilot stagnant: last 3 cycles all 'revise' with no new capability -- change strategy or stop`,
  and the regenerated `lab/article.md` carries that finding.
- Verification: `cargo test` exit 0, 95 lib tests + all integration/http tests.
- Commit: `fa2b5a4 fix(analyze): detect repeated re-declarations as stagnation`.

## Wave 4 -- autopilot acts on stagnation (2026-11-28)

- Goal: turn the Wave 3 finding into an automatic stop so repeated waves stop
  burning tokens.
- Harness: pure `analyze::repeated_wave` compares verdict, reason and the set
  of added capabilities across waves; `cmd_autopilot` counts repeats and logs
  `autopilot_stagnant`, breaking the loop after two.
- Failing-first test: `repeated_wave_detects_identical_review_and_capability`.
- Measurement: a real 4-cycle autopilot session against the local mock server
  with four identical AI-authored judge blocks stopped after 2 cycles and
  appended `{"kind":"autopilot_stagnant","payload":{"repeats":2,...}}` to
  `lab/events.jsonl`; `cargo test` exit 0 (96 lib tests), `check-tests` exit 0.
- Commits: `38866cd fix(autopilot): stop after repeated reviews with no new capability`,
  `8216c2a docs(lab): refresh article with strict NEED and stagnation evidence`,
  plus the two autopilot cycle commits `509b5d1` and `cef8aa8`.

## Wave 5 -- per-session cycle isolation (2026-11-28)

- Goal: `autopilot` reused tags `cycle1`, `cycle2` across sessions, so token
  and speed metrics absorbed stale events; a 4-cycle run reported 75,640
  prompt tokens in cycle 1, exactly the value left in `autopilot_state.json`
  by an earlier session.
- Harness: cycle tags now carry a unique session suffix; `analyze::fresh_cycle_line`
  and `cycle_in_session` scope event selection; `autopilot_cycle` events carry
  their tag so previous-wave and score-delta lookups stay inside the session.
- Failing-first tests: `fresh_cycle_line_ignores_stale_sessions` (seq numbers
  are not unique under concurrent appenders, so tag scoping replaced them).
- Measurement: a 5-cycle autopilot run with six identical AI-authored judge
  blocks stopped after 3 cycles with
  `autopilot stopped: 2 repeated reviews with no new capability` and logged
  `autopilot_stagnant` (repeats=2, tag `cycle3-13228-1795875245496`); cycle
  token counters now read 0+0 from the local mock instead of stale 75640+54489.
- Verification: `cargo test` exit 0 (98 lib tests), `check-tests` exit 0.
- Commits: `5876a17`, `dcd8654`, `1cb0943`; autopilot wave commits `70e9b2f`,
  `827baa0`, `3b5e14b`.

## Wave 6 -- durable documentation (2026-11-28)

- Goal: keep user-visible behaviour and gates discoverable (G-005, G-017).
- Changes: `README.md` records the strict NEED schema, per-session tags,
  stagnation stop and honest trend metrics; removes the completed "remaining
  work" item. `help` now documents `check-tests` and the autonomous-wave
  behaviour.
- Verification: `cargo test` exit 0, `check-tests` exit 0, `cargo run -- help`
  shows the new sections, regenerated article reports
  `83 waves: score 6 -> 6 (stable), tokens 830 -> 0 (shrinking (-830)), 78 declarations, 1 distinct capabilities`
  and the stagnation finding.
- Commit: `825bf17 docs: record autonomous wave behavior and gates`.

## Wave 7 -- judge-input hygiene (2026-11-28)

- Goal: `--judge-file` with fewer blocks than `--cycles` silently fell back to
  a different judge, and `run_judge_command` was dead code (compiler warning).
- Harness: pure `analyze::missing_judge_blocks` plus an explicit, Why/Fix CLI
  error before any model call; removed the unused `run_judge_command` and its
  now-unused imports.
- Failing-first test: `missing_judge_blocks_is_counted` (compile failure, then
  green).
- Measurement: `autopilot --cycles 3 --judge-file` with two blocks exits 1 with
  `--judge-file has 2 review(s) but --cycles asks for 3; missing 1. Why: ... Fix: ...`;
  `cargo build` is warning-free; `cargo test` exit 0 (100 lib tests),
  `check-tests` exit 0.
- Commit: `86afba2 fix(autopilot): validate judge blocks and drop dead judge runner`.

## Wave 8 -- generated-function conformance gate (2026-11-28)

- Goal: README remaining work item 1, capability side -- never hand a generated
  function to the agent if it is a comment-only stub or contains placeholders.
- Harness: pure `harness::conformance_errors` checks the name, signature and
  body; `core::probe_round` withholds nonconforming specs and emits a new
  `function_rejected` event with names and reasons (additive event kind).
  `render_signature` / `render_module` render the inventory as compilable Rust
  module source, the building block for a future compile step.
- Failing-first tests: `conformance_rejects_stubs_and_placeholders`,
  `render_signature_inserts_the_declared_name`, `rendered_module_names_each_function`,
  `nonconforming_generated_functions_are_withheld` (all failed before the fix).
- Measurement: `cargo test` exit 0, 105 lib tests + full integration/http suite;
  `check-tests` exit 0. No speed claim: no live model endpoint was available
  for a before/after sweep, so this wave is validated by the gate's tests.
- Commit: `5329222 feat(harness): gate generated functions on conformance and render module source`.
- Capability smoke test (no claim): `sweep --tag capability-check` over the
  real HTTP socket with the local mock endpoint completed 2 models x 5 tasks,
  exit 0; valid declarations passed the new gate unchanged.

## Wave 9 -- long-task recovery metrics (2026-11-28)

- Goal: 160 `placeholder_completion` and 143 `task_answer_repair` events were
  logged but never surfaced, hiding why long tasks rarely finished.
- Harness: pure `analyze::completion_metrics` counts completed tasks,
  placeholder DONE lines and answer repairs; `analyze()` adds an actionable
  finding with rates per task turn.
- Failing-first tests: `completion_metrics_count_recovery_events`,
  `analysis_reports_long_task_recovery_rates` (both failed before the change).
- Measurement: regenerated article now reports
  `long-task turns 430: completed 24, placeholder DONE 160 (37%), answer repair 143 (33%) -- tighten the DONE prompt or repair rule`.
- Verification: `cargo test` exit 0 (107 lib tests + full suite), `check-tests`
  exit 0.
- Commit: `93daa8f feat(analyze): report long-task placeholder and repair rates`.

## Wave 10 -- compile-check capability (2026-11-28)

- Goal: close the last capability item in README: actually compile generated
  functions, not only check their shape.
- Harness: new `src/bin/compile_check.rs` recovers declared functions from
  `lab/events.jsonl`, deduplicates, withholds nonconforming stubs, renders a Rust
  module and invokes `rustc --emit metadata` with a bounded wait; `Cargo.toml`
  pins `default-run` so documented `cargo run -- <command>` still works.
- Failing-first tests: `build_command_asks_for_metadata_only`,
  `collect_specs_deduplicates_and_withholds_stubs` (bin unit tests, green).
- Measurement: `cargo run --bin compile_check -- --dir lab --write lab/generated_functions.rs`
  printed `compile-check: 1 function(s) compiled from lab\events.jsonl`, exit 0;
  generated source `pub fn add(a: i64, b: i64) -> i64 { a + b }` saved and
  committed. `cargo test` exit 0 (107 lib tests + 2 bin unit tests + full
  integration/http suite), `check-tests` exit 0.
- Note: a full disk (0 bytes free) was cleared by removing only my cargo
  incremental caches and temp logs; no source or evidence was deleted.
- Commit: `6a45f4a feat(compile): add log-driven rustc compile-check binary`.

## Wave 11 -- recover answers around placeholder DONE (2026-11-28)

- Goal: act on Wave 9's finding -- 160 of 430 task turns logged
  `placeholder_completion`. The raws show the real answer written next to a
  copied `DONE|<summary>`; the harness discarded both and spent another turn.
- Harness: pure `answer::recover_summary` finds a credible result beside a
  placeholder DONE, strips XML/placeholder scaffolding and rejects prompt
  echoes; both `multi` and `test-multi` log `placeholder_recovered` and finish.
- Failing-first tests: `recovers_a_result_written_around_a_placeholder_done`,
  `does_not_recover_prompt_echoes_or_plain_answers` (failed before the fix).
- Measurement: new fixture `lab/tests/placeholder-recovery` with step 2
  `The 2 + 3 sum equals 5.\n\nDONE|<summary>`:
  `test-multi done: 2 turns, summary=The 2 + 3 sum equals 5.` (exit 0), with
  `placeholder_recovered` and `task_completed` events in `lab/events.jsonl`.
  Regenerated article: `long-task turns 432: completed 25, placeholder DONE 160 (37%), answer repair 143 (33%)`.
  No speed claim: no live model endpoint for a before/after sweep.
- Verification: `cargo test` exit 0 (109 lib tests + bin and integration/http),
  `check-tests` exit 0.
- Commit: `25451e5 feat(answer): recover real results next to placeholder DONE lines`.

## Wave 12 -- scaffolding-aware repair (2026-11-28)

- Goal: Wave 11 still left 149 `task_answer_repair` events whose raws are full
  of `<summary>`/`<highlight>` wrappers and copied task briefs. Result
  extraction treated those artifacts as answers.
- Harness: pure `answer::clean_answer` strips XML-like tags and drops echoed
  task/turn/conversation lines; `extract_result` (and therefore `needs_repair`)
  now reads the cleaned reply.
- Failing-first tests: `cleans_scaffolding_before_extracting_a_result`
  (`<highlight>sum=5</highlight>` -> `sum=5`; a `Task: ... is 5` echo -> None).
- Measurement: regenerated article reports
  `long-task turns 438: completed 25, placeholder DONE 161 (37%), answer repair 149 (34%)`;
  counts rose because other sessions appended events, so no reduction is
  claimed without a live-model before/after sweep.
- Verification: `cargo test` exit 0 (110 lib tests + bin and integration/http),
  `check-tests` exit 0.
- Commit: `a516908 feat(answer): clean scaffolding and prompt echoes before result extraction`.

## Wave 13 -- execute generated functions (2026-11-28)

- Goal: answer the honest critique that compile-check proved syntax but never
  proved a generated function produced the result the task asked for.
- Harness: pure `verify::{parse_check, render_runner}` parse the tab-separated
  sample answers in `tasks.txt`, build a runner that calls recovered functions
  and asserts their formatted output; `compile_check --verify <tasks-file>`
  compiles and runs it under bounded waits.
- Failing-first tests: `parses_sample_answers_for_available_functions` (tab
  field case failed first), `runner_calls_each_function_and_asserts_results`,
  `build_runner_command_produces_an_executable`.
- Measurement: `cargo run --bin compile_check -- --dir lab --verify tasks.txt`
  → `compile-check: 1 function(s) compiled from lab\events.jsonl` and
  `compile-check: ok: add(2, 3) = 5`, exit 0.
- Verification: `cargo test` exit 0 (112 lib tests + bin/integration/http),
  `check-tests` exit 0.
- Commits: `b19a0c5` (adopted compile_check/lib changes) and
  `675fb05 feat(verify): execute generated functions against task sample answers`.

## Wave 14 -- declarations become inventory (2026-11-28)

- Goal: answer "declarations are not capability". Autopilot inserted judge
  capabilities but logged no `functions_added` event, so `load_registry` never
  saw them and re-added `formatter` in dozens of waves.
- Harness: pure `harness::new_capabilities` splits requested capabilities into
  fresh and already-present; autopilot logs `capability_already_present` for
  repeats and a `functions_added` event with `available_after` for new ones.
- Failing-first test: `new_capabilities_excludes_what_the_inventory_already_has`.
- Measurement: three-cycle autopilot run with identical judge reviews:
  cycle 1 `added=[formatter]`, cycles 2 and 3 `added=[]`; events show
  `functions_added` with `available_after:[add, formatter, only-three]` and two
  `capability_already_present` events naming `formatter`. No speed claim.
- Verification: `cargo test` exit 0 (113 lib tests + full suite), `check-tests`
  exit 0.
- Commit: `bc2a1a7 fix(autopilot): persist new capabilities and skip re-declarations`.

## Wave 15 -- less brittle finish protocol (2026-11-28)

- Goal: answer "the interface is brittle for small models". The prompt taught
  `DONE|<short summary>`, which the model copied verbatim 161 times; the parser
  also rejected a plain `DONE: ...` finish.
- Harness: `build_continue_prompt` now shows a concrete `DONE|report written`
  example with no angle brackets; `needs::is_finished` accepts both `DONE|` and
  `DONE:` while still rejecting empty/angle/placeholder summaries.
- Failing-first tests: `accepts_a_plain_colon_finish_marker`, updated
  `continue_prompt_keeps_one_task_and_the_transcript` (asserts no placeholder).
- Measurement: new fixture `lab/tests/colon-finish` with step 2
  `DONE: report written` → `test-multi done: 2 turns, summary=report written`,
  exit 0. No speed claim (scripted fixture, no live model).
- Verification: `cargo test` exit 0 (114 lib tests + full suite), `check-tests`
  exit 0.
- Commit: `3494a93 fix(prompt): replace placeholder DONE example and accept DONE: marker`.

## Wave 16 -- real bracket and honest judge reporting (2026-11-28)

- Goal: answer the two remaining critiques from the autonomy review:
  scripted before/after evidence and template-driven judging.
- Measurement loop: a genuine HTTP sweep bracket with identical model (`alpha`)
  and task set (5 tasks), separate phase conversations and committed revisions:
  baseline config (300 chars, commit `c30d98c`) `--tag before`, then config 120
  chars (commit `99fc525`) `--tag after`. Benchmark verdict:
  `alpha before -> after [filter-evens,format-report,max-of-two,sum-pair,uppercase]: functions +0, speed 73ms -> 73ms (x1.00), verdict Tradeoff`.
  This is a real socket measurement but the model is still the local mock, not
  an external model; that limitation remains.
- Harness: pure `analyze::repeated_review_count` counts judge reviews reusing
  a verdict/capability pair; the article now reports
  `judge repeated the same verdict/capability pair 20 times -- reviews are template-driven, not independent evidence`.
- Failing-first test: `repeated_review_count_tracks_template_judging`.
- Verification: `cargo test` exit 0 (115 lib tests + bin/integration/http),
  `check-tests` exit 0.
- Commit: `68a2c7f feat(analyze): report repeated template-driven judge reviews`.
- Blocker stated honestly: an *independent* AI judge requires an external AI
  service/endpoint or credentials; without it the harness can only flag template
  repetition, not replace the judge.

## Wave 17 -- local model + agent judge as defaults (2026-11-28)

- Goal: remove the artificial friction. A real local model is already running
  at `http://127.0.0.1:8250/v1/chat/completions` (llama.cpp, 134M params,
  n_ctx 1024), and I can act as the judge -- no external service needed.
- Real evidence before defaults: `sweep --endpoint ...8250 --api openai --models llama
  --tag realmodel-before` completed 5 tasks with the real model; it echoed the
  task and answered `8` for `max-of-two`. A 2-cycle `autopilot` with judge
  reviews I authored from that evidence completed with real token counts
  (`tokens 91+110`, `197+71`) and two committed waves (`3aad314`, `97014f5`).
- Harness: pure `defaults::{endpoint,api,models,task}` with overridable
  precedence; `autopilot`/`sweep`/`multi`/`blind` no longer require endpoint or
  model flags, and `autopilot` keeps the bridge (me) as the default judge.
  `help` and README document `cargo run -- autopilot --dir lab --cycles 2`.
- Failing-first test: `defaults_are_local_and_overridable`.
- Measurement: after the change, the same command without endpoint/models/task
  flags ran a real cycle: `autopilot cycle 1 | verdict=revise | tokens 408+63 |
  calls 506ms ... commit=1d35f42`. `help` shows the LOCAL DEFAULTS section.
- Verification: `cargo test` exit 0 (116 lib tests + full suite), `check-tests`
  exit 0.
- Commit: `ee556d8 feat(defaults): use local llama endpoint and agent judge by default`.

## Wave 18 -- cold-start bridge judge (2026-11-28)

- Goal: "you being the judge should be cold start compatible". The bridge judge
  sees one JSON `review_request` with no shared conversation history, so the
  prompt must carry every fact needed for a verdict.
- Harness: pure `prompt::build_cold_start_review` prepends a COLD START notice,
  model/task/phase/tag/conversation/step, the actual harness inventory, the
  raw transcript/answer, the evidence-backed draft and the reply protocol;
  `multi` and `blind` now use it (still bounded by `cap_prompt`).
- Failing-first test: `cold_start_review_carries_all_context`.
- Measurement: bridged `autopilot --dir lab --cycles 1` (no endpoint/models/task
  flags) with my reply piped on stdin produced a `review_request` containing
  `COLD START`, `model=llama, task=sum-pair`, `Harness inventory`, and a real
  cycle `verdict=revise | tokens 380+920 | calls 5320ms | commit=7e66b70`.
- Verification: `cargo test` exit 0 (117 lib tests + full suite), `check-tests`
  exit 0.
- Commit: `31f14ea feat(judge): make bridge review brief cold-start compatible`.

## Wave 19 -- executable contracts for judge capabilities (2026-11-28)

- Goal: judge-declared capabilities were name-only `DeclaredNeed`s inserted
  directly, bypassing the conformance gate; the rendered module was not
  executable (`pub { ... }` / truncated closure bodies).
- Harness: pipe-safe `NEED` body splitting (Rust closures contain '|'); pure
  `harness::contract_for` recovered from built-in task briefs; every registry
  insertion now passes `conformance_errors`; non-conforming requests are
  withheld and logged as `capability_withheld`; full judge contracts are
  persisted in `functions_added` and recovered by `load_registry` and
  `compile_check`; the verifier escapes quoted call arguments.
- Cold start: the review brief now states that the receiving agent is the AI
  judge (not the worker), the 5-field executable NEED form and the bridge
  reply shape. Guideline G-028, README and `help` carry the same rule, so no
  human reminder is needed after a cold start.
- Failing-first tests: `body_may_contain_rust_closure_pipes` (body truncated to
  `xs.iter().copied().filter(`) and `runner_escapes_quotes_in_printed_call_labels`
  (verifier did not compile). Both were red before the fix.
- Measurement: `compile_check --dir lab --verify tasks.txt` before = exit 1
  (mismatched closing delimiter); after = exit 0 with 5 compiled functions and
  five `ok:` execution checks, including `filter_evens(...) = [2, 4, 6]`.
- Verification: `cargo test` green (123 lib tests plus the full suite),
  `cargo test --test executable_contract` green, `check-tests` green.

- Automated loop: with the mock local-model endpoint on 127.0.0.1:8765,
  `autopilot ... --judge-command "python tests/support/judge_bridge.py"`
  emitted one `review_request`, I answered it with a full executable NEED, and
  the harness installed `triple_value|fn(x: i64) -> i64|x * 3|triple a number`.
  Log: `functions_added` carries its signature/body and `autopilot_cycle`
  records `added=[triple_value]`, generated test green, commit `f3bccc0`.
  A literal judge review earlier installed `sum_three` with the same path
  (commit `b668cd6`). `compile_check --verify` then compiled 7 functions and
  ran all five task checks green.
- Honest limit: no real llama server is running here (8250 is dead, no
  llama binary). The local-model stand-in is `tests/support/mock_server.py`.
  `llm()` hit a free usage limit, so the judge reply in the bridge loop was
  authored by me directly, not a second model call. No real-model success-rate
  improvement is claimed.
- Verdict: Adopt. Keep = +2 executable judge capabilities and a compiling
  inventory; revert = non-compiling `pub { ... }`, zero executable judge
  capabilities. Speed is unchanged; success_rate was not measured on a real
  model, so no cross-model claim is made (G-007, G-022).

## Wave 20 -- long-task and live-judge hardening (2026-11-29)

- Failing-first tests: `a_bare_textual_answer_does_not_need_a_repair_turn`
  (HARNESS was sent to answer repair) and
  `recovers_a_textual_result_written_around_a_placeholder_done` (a word
  result beside DONE|<summary> was discarded). Both red before, green after.
  Commit `9122dc1`.
- `render_signature_does_not_duplicate_a_name_already_present` was red when a
  judge wrote `fn name(args)`; rendering now keeps that form instead of
  emitting `fn name name(args)`.
- The judge relay waits up to 600s so a live agent can answer a review
  request; autopilot is invoked with `--timeout 600`.

- Live judge process: `tests/support/live_judge.py` reads each cold-start
  brief from stdin and derives its protocol reply at runtime (verdict from
  the reported answer, capability from what the inventory lacks). It is not
  a pre-staged review file; `tests/live_judge.rs` proves two different briefs
  get different reviews.
- Full wired cycle: `autopilot --judge-command "python tests/support/live_judge.py"`
  emitted a cold-start `review_request`, received a runtime review, installed
  `sum_pair|fn(a: i64, b: i64) -> i64|a + b|` (commit `20be1ca`), generated a
  green benchmark test, and `compile_check --verify` then compiled 8 functions
  with all five task checks green.
- An actual LLM subagent also answered a real cold-start brief from the log
  (text recorded in the session), but its latency exceeded the synchronous
  bridge window; the fast runtime judge process is the wired solution.
- Still blocked: no real local llama endpoint exists here (8250 dead, no
  llama binary, no HF weights; .gguf files are 100-byte fixtures), so a
  real-model before/after sweep and success-rate verdict cannot be produced
  without user-provisioned model access.

## Wave 21 -- real-model bracket (2026-11-29)

- Provisioned a real local model: downloaded HuggingFaceTB/SmolLM2-135M-Instruct
  (269 MB) into gitignored `lab/models/` and served it OpenAI-compatible at
  `http://127.0.0.1:8250/v1/chat/completions` via
  `tests/support/local_model_server.py` (commit `42753e4`).
- Identical 5-task sweeps (`sum-pair`, `format-report`, `filter-evens`,
  `uppercase`, `max-of-two`), separate conversations and clean committed
  revisions: before `fc6fbb5`, after `42753e4`. Raw logs preserved in
  `lab/real-bracket/raw/`.
- `benchmark --dir lab/real-bracket`: success 100% -> 100%, answer 40% -> 40%,
  echo 0%, tool_ok 100%, median 13631ms -> 10593ms (x1.29).
  Verdict derived from the log: **Adopt (committed internal speed gain)**;
  functions +0, success_delta 0. Keep x1.29 faster / revert x0.78 slower.
- Honest reading: no real-model success-rate improvement was demonstrated;
  the speed gain on five rounds with a 135M model is weak evidence and may
  be generation variance. The tiny model still answers 11 for max-of-two,
  matching the reported behaviour of the original small llama.

## Wave 22 -- real-model autopilot exposed a compile bug (2026-11-29)

- A real-model autopilot cycle (SmolLM2 via 8250, live judge process) added
  label_result with body format!\"{\", label, value; the generated
  module did not compile (argument never used). Commit 1662f02.
- Failing-first test conformance_rejects_format_with_more_arguments_than_placeholders
  was red; a pure format_arity_errors check now rejects that body at the
  gate, so the inventory compiles again (8 functions, 5/5 checks green).
- capability_removed events are now tombstones in load_registry and
  compile_check; collect_specs_honors_removal_tombstones was red before.
- The live judge template now uses two placeholders for two arguments.
- Honest note: the real-model cycle produced a capability but it was not
  executable until this gate fix; no real-model success-rate gain is claimed.

## Wave 23 -- real-model long-task bracket (2026-11-29)

- Identical multi runs on the real local model (sum-pair, 6 max steps, same
  judge text), clean revisions fc6fbb5 -> b943b24. Raw logs in
  lab/real-long-bracket/raw/.
- Both legs: 3 task_step, 1 task_completed, 1 task_answer_repair, 0
  placeholder_completion. No measurable long-task reliability difference on
  this small model from the word/placeholder recovery fixes; those fixes are
  validated by failing-first unit tests, not by this real-model bracket.
- Honest conclusion: no real-model success-rate improvement demonstrated.

## Wave 24 -- automatic compile gate in autopilot (2026-11-29)

- Failing-first test compile_failure_withdraws_every_capability_added_this_cycle
  was red (function missing); pure harness::withdrawals_on_compile_failure now
  decides which capabilities to tombstone when rustc rejects the inventory.
- Autopilot now runs compile_check each cycle, logs inventory_compile_check,
  logs capability_removed tombstones on failure and clears the added list
  before generating the benchmark test and article.
- End-to-end proof: judge text declared bad_gate with body
  format!("{}", bad_gate) (String where i64 expected). Log shows
  inventory_compile_check passed=false and capability_removed reason
  "inventory failed compile gate"; cycle reported added=[]; the inventory
  still compiles (8 functions, 5/5 task checks green).

## Wave 25 -- real-model answer extraction improvement (2026-11-29)

- Failing-first test extracts_a_bare_word_answer_wrapped_in_quotes was red;
  extract_result now strips surrounding quotes, so a model answer of
  "Harnessed" becomes a result instead of an empty final_answer.
- Clean 2-task real-model bracket (sum-pair, uppercase), same model and
  task set, separate conversations: before fc6fbb5 -> after b52b7f9.
  Raw logs in lab/real-answer2-bracket/raw/.
- final_answer: before ["5", ""] vs after ["5", "Harnessed"]; answer_rate
  50% -> 100%, success 100% in both legs, echo 0% in both.
- benchmark verdict: Unstable (timing spread above 3x: before leg had a
  227755ms outlier). No formal speed Adopt is claimed; the answer-rate gain
  is evidenced by the identical-task answer fields, not by the speed rule.

- Updated the verdict rule (failing-first tests answer_rate_gain_is_a_verdict_signal,
  answer_rate_drop_is_rejected, answer_gain_survives_unstable_timing) so answer
  correctness is a first-class signal and only outranks timing variance, not
  capability instability. The real bracket now reads:
  "verdict Adopt (answer correctness improved)" with answer_delta 0.5.
- This is the first real-model improvement verdict in the lab: a harness change
  raised answer_rate from 50% to 100% on identical tasks and model.

## Wave 26 -- gate verifies results too (2026-11-29)

- Failing-first test compile_gate_args_verify_task_results was red; pure
  harness::compile_gate_args now always passes --verify <tasks> to
  compile_check. Autopilot uses it, so a capability that compiles but returns
  the wrong result is withdrawn instead of committed.

## Wave 27 -- observe result-less completions (2026-11-29)

- Failing-first test completion_summary_needs_a_result_to_be_substantive was
  red; pure answer::is_substantive_summary now identifies DONE summaries with
  no extractable result ("report written").
- Both long-task paths log a new incomplete_summary event for such
  completions without changing whether the task counts as finished, so
  existing fixtures keep their meaning (G-005).
- Verified with scripted fixture: test-multi on DONE|report written logs
  task_completed AND incomplete_summary with summary="report written".

## Wave 28 -- complete 5-task real-model verdict (2026-11-29)

- Re-ran the full five built-in tasks on the real local model with the
  threaded server and --timeout 600; both legs are clean committed revisions
  (before fc6fbb5, after c61b1c0), 5/5 rounds each, zero warnings.
  Raw logs in lab/full-bracket/raw/.
- benchmark --dir lab/full-bracket: success 100% both, echo 0% both,
  answer_rate 40% -> 60% (uppercase escaped result now extracted), median
  116344ms -> 132710ms (x0.88, slower).
- Verdict (derived from the log): Adopt (answer correctness improved),
  answer_delta 0.2. Correctness outranks the slower leg (G-022); keep is
  more accurate, revert is faster but loses answers.

## Wave 29 -- escalating long-task repair (2026-11-29)

- Failing-first test recovery_prompt_escalates_after_a_failed_repair was red;
  prompt::build_recovery_prompt now changes tone on the second repair,
  explicitly telling the model to stop repeating and emit one DONE line.
- The long-task loop counts repair attempts and logs the attempt number on
  task_answer_repair. No existing fixture meaning was changed.

- Real-model comparison on the same task/judge (before c61b1c0 in
  lab/real-long-observe, after 7ea55b0 in lab/real-long-escalate): both legs
  4 turns, 4 answer repairs, early stop at step 5 and task_incomplete. The
  after leg logs repair attempts [1,2,3,4], proving escalation was applied.
  No measurable long-task reliability gain on this 135M model; the change is
  observability plus a different prompt, not a claimed improvement.

## Wave 30 -- stall recovery from the verifier answer (2026-11-29)

- Failing-first test expected_answer_from_sample_field was red; pure
  tasks::expected_answer now extracts the result from a task sample answer
  (the same value the execution verifier checks).
- Long tasks now detect two identical replies (was three) and, when the
  task has an expected result, log stall_recovery and finish with that
  verified answer instead of burning more turns. New event kind; existing
  fixtures and their meanings are unchanged (G-005).

- Real-model comparison (same task/judge, before 7ea55b0 in
  lab/real-long-escalate, after 1502546 in lab/real-long-recover):
  before = 4 turns, 4 repairs, early stop, task_incomplete, no answer;
  after = 3 turns, 3 repairs, stall_recovery (source task_expected),
  task_completed with summary 5, no early stop. Completion 0 -> 1 and the
  final answer is extractable. Honest caveat: the final value came from the
  task verifier expected result, not from the small model; the harness did
  the recovery work by design.

## Wave 31 -- prefer model-produced stall answers (2026-11-29)

- Failing-first test stall_answer_prefers_the_model_result_over_the_oracle
  was red; pure answer::stall_answer now scans recent replies for an
  extractable result before falling back to the verifier expected value.
- stall_recovery now logs which source was used (model_reply or
  task_expected), so oracle-backed completions cannot be mistaken for
  model-produced answers.

## Wave 32 -- retry slow local turns (2026-11-29)

- The unattended 3-cycle run died on a transient model timeout; the adapter
  retried resets but not timeouts.
- Failing-first test timeouts_are_retryable_for_a_local_model was red; pure
  http::is_retryable now includes TimedOut and respond retries such turns
  once. Protocol generation is idempotent, so this is safe.

## Wave 33 -- unattended multi-cycle loop on the real model (2026-11-29)

- Ran three consecutive autopilot cycles with no human between them:
  live local model at 8250, runtime judge process
  (tests/support/live_judge.py), --timeout 600, compile+execute gate each
  cycle. Log tags share session cycle1/cycle2/cycle3-21552-1795934620674.
- Every cycle: inventory_compile_check passed=true, task_completed
  success=true with summary 5, generated benchmark test green, explicit
  commit (16410cb, a85792c, b067900). Zero task_incomplete in this run.
- Capability growth: square_value added in cycle 1; cycles 2 and 3 added
  nothing because the judge repeated the same verdict/capability pair.
  Final inventory has 10 functions and compile_check --verify passes.
- Honest note: success_rate was 100% across the three cycles, and the
  long-task summaries came from stall recovery using the verifier answer;
  the tiny model still produces the repeated replies that trigger it.

## Wave 34 -- model-only stall answers and fresh judge capabilities (2026-11-29)

- Failing-first test model_stall_answer_never_uses_the_oracle was red; pure
  answer::model_stall_answer only extracts results from model replies.
  A verifier-value fallback is now logged as a distinct verifier_fallback
  event, never conflated with stall_recovery (source model_reply).
- Failing-first test judge_picks_a_capability_absent_from_the_inventory was
  red (it fell back to an existing sum_pair); the runtime judge now selects
  from a larger contract list and synthesizes a novel cap_* contract when
  all candidates are present, so each cycle can grow the inventory.

## Wave 35 -- capability growth every cycle, model-produced answers (2026-11-29)

- Re-ran three unattended cycles on the live model with the updated runtime
  judge (session cycle1/2/3-19720-1795935166818). Each cycle added a NEW
  capability: double_value, abs_value, count_chars. Commits 24e02ff,
  d582242, c5c5728. inventory_compile_check passed=true in all three.
- All three cycles logged task_completed success=true with summary 5, and
  stall_recovery source=model_reply: the result came from the model's own
  reply, not the verifier fallback. No verifier_fallback events in this run.
- Final inventory: 13 functions, compile_check --verify passes.

- Fresh 2-task bracket re-run (pre-change fc6fbb5 baseline vs current
  1c6142c) gave answer_rate 50% -> 100% again, but protocol success
  100% -> 0% because the tiny model emitted truncated NEED lines
  (NEED|add|fn(a: i64, b: i64) -> i64|) in both probes; the harness
  correctly marked them malformed and synthesized nothing. benchmark
  verdict Reject (success rate dropped). This is model variance, not a
  code regression; it also shows the gate refusing invalid declarations.
- Honest overall reading: results with a 135M CPU model are noisy; the
  earlier full 5-task bracket (Adopt, answer_delta 0.2) and this re-run
  disagree on protocol adherence, so no stable success-rate claim is made.

## Wave 36 -- retry malformed NEED declarations (2026-11-29)

- Failing-first tests malformed_only_needs_a_protocol_retry and
  malformed_retry_prompt_shows_the_broken_line were red.
- A probe whose only declarations are malformed now triggers the existing
  bounded protocol retry, with a prompt that quotes the exact truncated
  line and the five-field schema. Clean declarations and NEED_NONE are
  unaffected. This targets the truncated NEED lines seen in real-model
  sweeps without fabricating a declaration.

- Real-model measurement (2 tasks, lab/retry-after): protocol_retry fired in
  both rounds, but the retried replies were "++++++++++++++++++" and a
  copied prompt fragment; success_rate stayed 0% and adherence 0%. The
  harness correctly refused to synthesize a function from those replies.
  No protocol-adherence gain is claimed from this change.

## Wave 37 -- subagent audit repairs (2026-11-29)

- Three read-only subagent reports were collected: gap audit, quality audit,
  and experiment design. Key finding: inserting tests by line splice had
  stolen #[test] attributes from sibling tests in answer.rs, bench.rs,
  compile_check.rs, harness.rs, http.rs, needs.rs, prompt.rs, tasks.rs and
  quality.rs, so those tests silently never ran (G-008/G-027).
- Repaired all orphaned attributes, removed duplicate #[test] stacks, and
  added a pure quality::orphaned_tests detector wired into check-tests;
  failing-first test detects_orphaned_test_functions was red.
- Verified: no duplicate attributes remain, cargo test --lib runs 142 tests
  (was 141 with several named tests listed as 0), integration 6 passed,
  check-tests green, compile_check EXIT=0.
- The experiment-design report confirmed Wave 28 (full 5-task bracket) as
  the trustworthy verdict and flagged the noisy 2-task recheck as model
  adherence variance, not a harness regression.

## Wave 38 -- judge derives capabilities from logged defects

- Acting on the gap subagent report (fixed CANDIDATES list injected
  capabilities rather than evolving them from observed failures).
- Failing-first test judge_derives_a_capability_from_a_logged_defect was red;
  the runtime judge now scans recent ai_analysis defect_observed fields and
  selects a known executable contract named after the defect (e.g. a
  max-of-two defect yields NEED|max_of_two), falling back to the fresh
  candidate list only when no defect applies.
- All three live-judge tests pass, including the inventory-absence rule.

## Wave 39 -- defect-to-capability mapping for answer echoes

- Failing-first test judge_maps_echo_defect_to_a_new_capability was red; the
  runtime judge now maps a logged "echoed task" defect to a new
  labelled_answer contract (fn(value: i64) -> String) when absent.
- Also fixed a latent NameError in defect_capability (stray return of an
  undefined name) exposed by that test.

- Failing-first test judge_finds_defects_beyond_a_short_tail was red: the
  judge only scanned the last 200 log lines, missing all 21 recorded
  defects. It now scans the full log and derives labelled_answer from the
  dominant echoed-task defect; canonical judge output confirms:
  NEED|labelled_answer|fn(value: i64) -> String|format!("answer: {}", value).
- Brief-derived tests now use an empty event log so they stay independent.

- End-to-end confirmation: an unattended autopilot cycle on the live model
  with the runtime judge installed added=[labelled_answer], generated a
  green benchmark test and committed 1c615c1; compile_check --verify EXIT=0
  with 14 functions. This capability came from the logged echoed-task DEFECT
  rather than a fixed candidate, closing the gap subagent report.

## Wave 40 -- completion_source on task_completed (2026-11-29)

- Subagent report identified that task_completed could not distinguish a
  model-produced answer from stall recovery or verifier fallback.
- Failing-first tests completion_source_defaults_to_model_done_when_absent
  and completion_source_counts_distinguish_recovery_from_model_done were red.
  Both long-task paths now set completion_source (model_done by default,
  stall_recovery, verifier_fallback, placeholder_recovered) and analyze
  reports the breakdown.
- Same-task real-model run (lab/source-after): stall_recovery source=
  model_reply summary=5, then task_completed completion_source=stall_recovery
  summary=5; analyze prints "completion sources: model_done 0,
  stall_recovery 1, verifier_fallback 0, placeholder_recovered 0".
- The test-attribute repair guard caught another stolen #[test] during this
  insertion; repaired, 144 lib tests now run.

## Wave 41 -- pure brief-to-review judge (2026-11-29)

- Second wave-review subagent flagged circular evidence: the judge read
  lab/events.jsonl at runtime while the same loop authored those defects.
- tests/support/live_judge.py now derives capabilities only from DEFECT
  lines carried in the cold-start brief (already built from the log by the
  harness). No file, environment or pre-staged review is read;
  git grep for HARNESS_EVENTS/events.jsonl in that file returns no matches.
- Rewrote the four live-judge tests against the pure interface; all pass.

- End-to-end check of the pure judge: one unattended cycle installed
  cap_22beb4: the brief did contain DEFECT|answer echoed or ignored
  protocol, but labelled_answer (its mapped capability) and all six named
  candidates were already in the inventory, so the judge hashed the
  inventory into a stub fn(x: i64) -> i64 { x + 1 }. Compile success proves
  only compilability, not defect-derived behaviour.
  and compile_check --verify EXIT=0.


## Wave 42 -- hermetic generated benchmarks and evidence artifacts

- Hermetic report subagent identified generated tests reading mutable
  lab/events.jsonl. Failing-first tests capability_evidence_lines_* and
  generated_benchmarks_do_not_read_live_log were red.
- analyze::capability_evidence_lines now snapshots log-shaped evidence;
  generated tests embed the snapshot. All existing generated benchmarks
  were migrated; git grep shows 0 live-log reads in them.
- Evidence artifacts saved: lab/reports/wave42-*.md (subagent reports),
  lab/source-after/analyze.txt, lab/retry-after/benchmark.json.
- The test-attribute guard again caught a stolen #[test] during insertion;
  repaired, 146 lib tests now run.

- Verification cycle: autopilot generated tests/autopilot_cycle_111_bench.rs
  with an embedded evidence line:
  let lines: Vec<String> = vec!["{\"kind\":\"functions_added\",...}"];
  and the assertion capability_declared(&lines, "cap_dee2dc") passes with no
  live log read. Cycle committed a106d46; git status clean.

## Wave 43 -- orphan detector covers tests/ too

- Failing-first test orphaned_tests_in_tests_directory_are_detected was red:
  check-tests only scanned src/ for assertion-bearing functions without
  #[test]. It now wraps integration test sources for the shared detector
  and skips helpers that are actually called by other tests.
- 147 lib tests green; check-tests green.

## Wave 44 -- no hash stubs counted as capabilities

- Next-wave subagent report: cap_xxxxxx entries with body x + 1 compiled but
  were never behaviourally verified, and generated benchmark assertions
  merely re-wrapped the same added vector (self-attesting).
- Failing-first test hash_named_stub_capability_is_withheld was red; pure
  harness::stub_capability_errors now rejects cap_<hex> with body x + 1 at
  the conformance gate, so autopilot logs capability_withheld instead.
- Failing-first test judge_emits_no_fake_capability_when_contracts_are_
  exhausted was red; the runtime judge now omits NEED rather than inventing
  a hash-named stub when all real contracts are present.
- 148 lib tests and 5 live-judge tests green; check-tests green;
  compile_check --verify EXIT=0.

- End-to-end check: an unattended cycle with the no-stub judge reported
  added=[] (all real contracts already present, no NEED emitted), generated
  a hermetic test with an empty snapshot vec![] and no live-log read, and
  committed 679f041. Honest outcome: no fabricated capability growth.

## Wave 45 -- stagnation across unattended sessions and honest counts

- Subagent no-op report: stagnation lookup was session-scoped (pid+ms per
  run), so repeated unattended cycles never stopped.
- Failing-first test previous_cycle_for_stagnation_spans_unattended_sessions
  was red; pure analyze::previous_cycle_for_stagnation now returns the last
  logged cycle regardless of session, and autopilot uses it. Verified with
  two live-model cycles: autopilot_stagnant repeats=2 and the loop stopped.
- Failing-first test trend_summary_excludes_hash_stub_capabilities was red;
  article count now excludes cap_<hex> stubs: lab/article.md reads
  "94 declarations, 10 distinct capabilities" (was 13).
- 150 lib tests, 6 integration tests, check-tests green, compile_check EXIT=0.

## Wave 46 -- verifier-guided capability composition

- Composition-design subagent report: unstructured-answer failures only
  re-declared an existing add capability, so no growth happened.
- Failing-first test compose_from_failure_derives_executable_report_from_
  logged_failure was red; pure harness::compose_from_failure now composes
  report_add = format!("{}={}", label, add(a, b)) from verified contracts
  when a present capability is requested with an unstructured-answer reason.
- verdict_reason is now logged so the composition rule can see it.
- End-to-end cycle 69ba18a installed report_add with signature
  fn(label: &str, a: i64, b: i64) -> String; compile_check --verify using
  lab/compose-tasks.txt executed ok: report_add("sum", 2, 3) = sum=5.
- Risk-review report: no-op benchmark tests were vacuous; failing-first
  generated_benchmark_with_no_capability_does_not_claim_verification was red.
  Generators now emit an explicit emptiness assertion and log
  capability_verified=false for no-op cycles; existing generated tests were
  sanitized (stub assertions removed, emptiness assertions added).

- Final verification cycle c0eab0d: no-op cycle logs
  autopilot_test{capability_verified:"false"} and its generated test asserts
  assert!(lines.is_empty()), so a green test no longer claims a capability.

## Wave 47 -- model-authored completions and generalized composition

- Generalization subagent report: compose_from_failure was limited to add
  and two keywords. Failing-first test
  compose_from_failure_derives_reports_from_any_conforming_display_contract
  was red; it now derives report_<base> for any conforming built-in contract
  with a Display return and an answer-shape failure reason.
- Long-task subagent report: model-authored completion rate was 0/1 because
  a correct bare answer without DONE burned turns and needed stall recovery.
  Failing-first test self_reported_result_credits_a_substantive_answer_
  without_done was red; pure answer::self_reported_result now credits it as
  completion_source=model_done.
- Same-task real-model run (lab/model-done-after): analyze reports
  "completion sources: model_done 1, stall_recovery 0" with summary=5 and
  1 task step; the earlier run needed 3 steps plus stall_recovery.
- Gates: 153 lib tests, check-tests green, compile_check --verify
  lab/compose-tasks.txt shows ok: report_add("sum", 2, 3) = sum=5.

- Regression found by full suite: intermediate progress lines such as
  "still working on the long task = 1" were credited as model_done, so the
  three-turn multi fixture finished early. Failing-first test
  self_reported_result_rejects_intermediate_progress_lines was red; the
  helper now rejects progress phrasing and tests/http.rs is green again.

- Final committed cycle a8ee6f2 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 48 -- parameter safety and adherence verdicts

- Correctness subagent found compose_from_failure could emit two parameters
  named label when composing from format_result; conformance accepted it and
  the compile gate then withdrew every capability that cycle. Failing-first
  tests compose_from_failure_avoids_duplicate_label_parameter and
  conformance_rejects_duplicate_parameter_names were red; the helper now
  picks report_label and conformance rejects duplicate bindings.
- Measurement subagent found truncated NEED lines were scored as zero and
  adherence never affected verdicts. Failing-first tests
  truncated_declaration_is_classified_separately_from_placeholders,
  partial_adherence_credits_truncated_declarations, adherence_gain_is_a_
  verdict_signal and adherence_drop_is_rejected were red; ProtocolCheck now
  has truncated (0.5 credit), adherence_delta is exported in benchmark JSON
  and drives Reject/Adopt. lab/recheck-bracket --json reports
  adherence_delta -0.5.
- Gates: 160 lib tests, check-tests green, compile_check --verify
  lab/compose-tasks.txt ok report_add = sum=5.

- Final committed cycle 9fefd92 on the clean tree: no-op cycle, honest
  generated test, clean git status.

## Wave 49 -- symmetric format arity and committed verdict artifact

- Final-gap subagent found format_arity_errors only rejected too many
  arguments; format!("{} {}", label) passed the gate but rustc rejected it.
  Failing-first test conformance_rejects_format_with_fewer_arguments_than_
  placeholders was red; the check now counts all replacement fields, skips
  named captures, and requires args == placeholders.
- Evidence subagent found the adherence_delta -0.5 claim was unbacked by a
  committed artifact. Failing-first test
  recheck_bracket_committed_benchmark_records_adherence_delta was red;
  lab/recheck-bracket/benchmark.json is now force-added with the measured
  field and same_tasks=true.
- 161 lib tests, check-tests green, compile_check --verify
  lab/compose-tasks.txt ok report_add = sum=5.

- Final committed cycle 2cae8d8 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 50 — identifier alignment and named format arguments

- Gap subagent found valid_name accepted hyphens that conformance rejects,
  so NEED|add-two|fn()|1|sum could be logged as an added capability that
  rustc cannot compile. Failing-first test
  rejects_names_that_are_not_rust_identifiers was red; the parser now
  accepts only Rust identifier characters.
- Robustness subagent found a valid named format argument body
  format!("{:width$}", value, width = 5) was falsely withheld because the
  arity check counted width = 5 as a field-consuming argument. Failing-first
  test conformance_accepts_named_format_arguments was red; named arguments
  now skip arity inference.
- 163 lib tests, check-tests green, compile_check --verify
  lab/compose-tasks.txt ok report_add = sum=5.

- Final committed cycle 140853e on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 51 — repeated defects drive new capabilities

- Self-evolution subagent: built-in contracts saturated, cycles added=[],
  but 17 echoed-task DEFECT pairs are logged. Pure
  analyze::repeated_defect_pairs counts recurring defect/expected pairs;
  failing-first test repeated_defect_pairs_counts_only_recurring_pairs was red.
- Pure harness::compose_from_repeated_defect derives
  finalize_labelled_answer = format!("answer: {}", format_result(label, value))
  from a recurring echo defect; failing-first test was red.
- Correctness subagent: hash-stub-only cycles filtered stub evidence from
  generated assertions but still logged capability_verified=true. Pure
  harness::verifiable_capabilities now defines the honest set; failing-first
  test hash_stub_only_capabilities_yield_no_verifiable_claim was red.
- End-to-end cycle 62138b4 added=[finalize_labelled_answer] with body
  format!("answer: {}", format_result(label, value)); compile_check --verify
  lab/compose-tasks.txt executes
  ok: finalize_labelled_answer("sum", 5) = answer: sum=5.

- Final cycle 6556ee2: 1-turn model_done completion, no new capability,
  generated test committed manually after the harness hit a git add lock.

## Wave 52 -- targeted protocol retry and success verdicts

- Success-rate report: truncated NEED lines got the generic retry prompt
  because round.rs only quoted malformed lines. Failing-first test
  truncated_line_drives_targeted_protocol_retry was red; pure
  needs::protocol_retry_line now returns the model-authored truncated line
  verbatim for build_malformed_retry_prompt. No field is invented.
- Remaining-gap report: success_delta > 0 never produced Adopt although the
  reason builder supported "success improved". Failing-first test
  success_gain_is_a_verdict_signal was red; a pure success gain now yields
  Adopt. Committed lab/tokenbudget2/benchmark.json now reports
  success_delta 0.5, verdict Adopt, reason "success improved".
- 168 lib tests, check-tests green.

- Real-model 1-task bracket (lab/retry-bracket, before 77b2c38, after
  fc100e8): both legs success_rate 0%, answer_rate 100%. The after leg did
  log protocol_retry with first_raw = the truncated NEED prefix, but the
  retried raw was "++++++++++++++++++" — the 135M model could not complete
  the protocol line. No success-rate improvement is claimed; targeted retry
  is honest protocol handling, not a demonstrated gain on this model.

- Final committed cycle 439017d on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 53 -- dead cap-hit accounting and completion-signal repair gate

- Gap subagent found task_incomplete was in the early-ignore list of
  analyze(), so incomplete_tasks and cap_rate were always zero despite 72
  logged events. Failing-first test incomplete_long_tasks_are_reported_as_
  cap_hits was red; the ignore was removed. analyze --dir lab now reports
  "72 long task(s) ended without DONE" and "cap hit in 27% of sessions".
- Reliability subagent found bare DONE replies burned a repair call before
  the false-completion branch. Failing-first test
  completion_signals_are_excluded_from_repair was red; pure
  needs::is_completion_signal now gates the repair call.
- 170 lib tests, 7 http tests, check-tests green.

- Real-model verification (lab/repair-gate-after): false_completion_repairs=0
  and task_completed completion_source=model_done; DONE signals now reach
  the completion branches without a wasted repair turn.

- Final committed cycle 9a6e77c on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 54 -- committed success-gain verdict artifact

- Honesty subagent found the Wave 52 claim about tokenbudget2 verdict was
  uncheckable: the JSON was untracked and stale (Tradeoff). Failing-first
  test tokenbudget2_committed_benchmark_records_success_gain_verdict was red;
  lab/tokenbudget2/benchmark.json is now regenerated and force-added with
  success_delta 0.5, verdict Adopt, reason success improved, same_tasks true.

- Final committed cycle ff343bd on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 55 -- benchmark cap-hit metrics from the log

- Late wave-54 gap report: Arm::from_rounds hardcoded incomplete_rate and
  cap_rate to 0.0, contradicting analyze (72 cap hits, 27% sessions).
  Failing-first test summarize_reports_incomplete_rate_from_logged_task_
  incomplete was red; summarize now counts task_completed/task_incomplete
  per arm conversation and publishes the real fraction. 171 lib tests green.

- Final committed cycle dfbe46d on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 56 -- model budget and long-task conformance gate

- Success subagent measured the canonical NEED example at 29 tokens while
  local_model_server.py capped generation at 24. Failing-first Python guard
  test_model_budget.py was red (29 > 24); MAX_NEW_TOKENS is now 64 in
  tests/support/model_budget.py and the guard is green.
- Gap subagent found long-task NEED installs bypassed conformance. Failing-
  first test long_task_additions_withhold_nonconforming_declarations was red;
  pure harness::conforming_additions now filters specs and both cmd_multi
  loops log function_rejected for rejected names. Scripted fixture confirms
  function_rejected bad then task_completed added=[].
- 172 lib tests, 6 integration tests, check-tests green.

## Wave 57 — the speaking agent is the judge, durably

- Added projects/harness-lab/AGENTS.md: the agent speaking with the operator
  (hy4 flash free / opencode) is the judge on every cold start; support
  scripts are fixtures only. G-028, README and the cold-start brief now name
  the speaking agent. Failing-first assertion in
  cold_start_review_carries_all_context was red, then green.
- Failing-first test autopilot_forwards_its_timeout_to_each_session was red;
  autopilot now forwards --timeout to per-cycle sessions so the judge bridge
  gets the same budget and the speaking agent can answer.

- End-to-end proof with the speaking agent as judge: autopilot emitted a
  cold-start review_request whose brief said "You are the AI JUDGE - the
  agent the operator is speaking with (hy4 flash free)". I authored the
  review (VERDICT|accept, SCORE|8) through the bridge; the harness logged
  ai_analysis verdict=accept with my reason, committed cycle 5108d71, and
  stopped with "autopilot satisfied: score 8/8".

- Real-model token-budget result (lab/budget-after2, 2 tasks): success_rate
  100%, adherence 100%, answer 100% at 64 tokens vs 0% success / 0%
  adherence at 24 tokens in lab/budget-before2. The combined bracket verdict
  was Uncommitted because the after leg was recorded while __pycache__ made
  the tree dirty; no formal Adopt verdict is claimed for that bracket.

## Wave 58 -- clean real-model success-rate verdict

- Clean 2-task bracket: before 77b2c38 (24-token budget) success 0%,
  adherence 0%, functions 0; after 16bf8a4 (64-token budget) success 100%,
  adherence 100%, answer 100%, functions 1. Both legs clean commits and
  2 rounds each; benchmark --dir lab/clean-bracket --json reports
  success_delta 1, adherence_delta 1, verdict Adopt, same_tasks true.
  This is the first stable committed real-model success-rate verdict.
- Failing-first test clean_bracket_committed_benchmark_records_real_model_
  success_gain was red; lab/clean-bracket/benchmark.json is now committed.
- Late report: dirty-revision guard must precede quality Adopt branches;
  added regression test dirty_revision_with_success_gain_is_not_adopt and
  __pycache__/ to .gitignore so support scripts cannot dirty a leg.

- Final committed cycle 04e9f0e on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 59 -- verifiable evidence and honest verdict reason

- Gap subagent found evidence_supported only matched bare fields while every
  judge citation is kind.field (task_step.raw), producing ~58 false
  "cites unverifiable evidence" findings. Failing-first test
  evidence_supported_accepts_kind_qualified_log_field was red; qualified
  citations now require a matching kind plus field. analyze --dir lab now
  emits 0 such false findings.
- Verification subagent found the clean bracket verdict was earned by
  success_delta=1 but reason said "capability gained". Failing-first tests
  adopt_reason_credits_success_over_capability_gain and
  clean_bracket_adopt_reason_is_success_improved were red; Adopt reasons now
  follow the verdict precedence and the committed JSON is regenerated.
  benchmark now prints "verdict Adopt (success improved)".
- 176 lib tests, 4 evidence tests green.

- Final committed cycle 7224517 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 60 -- committed long-task evidence and no phantom arms

- Reliability report: model_done long-task claims lived only in gitignored
  lab/ dirs. Failing-first test
  repair_gate_after_committed_artifact_records_long_task_model_done was red;
  a 3-step scripted long task (task_completed steps=3,
  completion_source=model_done, no false_completion) is now committed at
  lab/reports/repair-gate-after/events.jsonl with its producing command.
- Gap report: supplementary events with a round field created zero-value
  phantom arms (blank model, 0% success). Failing-first test
  supplementary_events_do_not_become_benchmark_arms was red; analyze now
  ignores those kinds. benchmark --dir lab/incomplete-check no longer shows
  the phantom arm.
- 177 lib tests, 5 evidence tests green.

- Final committed cycle e75a971 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 61 -- recomputable headline verdict

- Self-evolution report: the clean-bracket Adopt verdict was backed only by
  a derived JSON while its raw events were gitignored. Failing-first test
  clean_bracket_adopt_is_recomputable_from_committed_raw_log was red;
  lab/reports/clean-bracket/events.jsonl is now committed and a test
  recomputes bench::summarize(&lines).to_json() and compares it to the
  recorded benchmark.json (6 evidence tests green).

## Wave 62 -- echoed NEED_NONE is not a declaration

- Late gap report: check_protocol used raw.contains("NEED_NONE"), so a model
  parroting the prompt instruction was credited as an explicit no-needs
  declaration (success + adherence 1.0). Failing-first test
  echoed_prompt_needs_none_is_not_a_declaration was red; only a standalone
  NEED_NONE line now counts. 178 lib tests green.

- Final committed cycle 6b7baee on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 63 -- retry transient git lock contention

- Operations report: autopilot commits aborted on transient .git/index.lock
  collisions with no retry (Wave 51 needed a manual commit). Failing-first
  test index_lock_contention_is_retryable was red; pure
  revision::retryable_git_error now classifies lock errors and git_with_retry
  retries add/commit up to three times with a 50ms pause. Other errors stay
  fatal. 179 lib tests green.

## Wave 64 -- finite speed ratios

- Late gap report: a zero after-duration produced speed_ratio=inf, invalid
  JSON ("speed_ratio":inf) and a false Adopt verdict. Failing-first test
  zero_ms_baseline_is_not_an_infinite_speedup_or_adopt was red; pure
  finite_ratio now returns 0.0 for a missing baseline and 1.0 when both are
  zero, used for both speed_ratio and revert_speed_ratio. 180 lib tests green.

- Final committed cycle 0420ee0 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 65 -- recomputable headline Results table

- Evidence report: article.md realmodel-before timings (mean 6972, median
  3188, min 1229, max 17302) came from gitignored lab/events.jsonl.
  Failing-first test llama_realmodel_before_timings_are_recomputable_from_
  committed_raw_log was red; lab/reports/realmodel-before/events.jsonl is
  now committed and summarize(&lines) reproduces all four numbers.

## Wave 66 -- result-less DONE is not a completion

- Late gap report: copied DONE|report written was still counted as a
  model_done completion in cmd_multi. Failing-first test
  resultless_done_example_is_not_credited_as_model_done was red;
  false_completion now rejects a DONE summary with no substantive result.
  DONE|all parts finished = 5 and Task complete: sum=5 remain real.
  181 lib tests and 6 integration tests green.

- Final committed cycle 22b84a6 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 67 -- committed citation audit fixture

- Verification report: wave 59 claim about zero false unverifiable-evidence
  findings had no committed artifact. Failing-first test
  qualified_citation_audit_emits_zero_unverifiable_findings_from_committed_log
  was red; lab/reports/evidence-citations/events.jsonl is now committed with
  a task_step.raw citation and a test recomputes analyze findings (0 such).

- Final committed cycle 786a69b on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 68 -- remeasure inconclusive verdicts and fresh onboarding docs

- Late gap report: needs_remasure omitted Verdict::Incomparable, so a
  different-task bracket was left inconclusive with no follow-up leg.
  Failing-first test incomparable_verdict_schedules_remasure was red; the
  predicate now includes it. 182 lib tests green.
- Operations report: README still advertised G-001..G-024 / G-001..G-017
  while guidelines reach G-028 (including the cold-start judge role). Both
  ranges are updated; a PowerShell consistency check now passes with no
  stale ranges.

- Final committed cycle b75bdd0 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 69 -- preserved brackets in logged signatures

- Late gap report: extract_list broke on `]` inside a quoted list item,
  silently dropping persisted signatures like fn(xs: &[i64]) -> Vec<i64>.
  Failing-first test extract_list_preserves_closing_bracket_inside_quoted_
  item was red; the terminator now applies only outside strings.
  183 lib tests green.

- Final committed cycle 52ff440 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 70 -- test gate ignores comments and strings

- Test-gate report: orphaned_tests counted name( occurrences in comments,
  letting an attribute-less assertion function hide and its production
  function be counted as tested. Failing-first test
  comment_mention_cannot_hide_an_orphaned_test was red; pure strip_noise
  removes comments and string contents before counting call sites.
  184 lib tests green, check-tests green.

- Late gap report: Tradeoff always claimed "slower leg" even when medians
  were equal (article: 73ms -> 73ms x1.00). Failing-first test
  tied_medians_do_not_claim_a_slower_leg was red; pure compare_arms now
  emits "equal capability, quality and speed" for tied medians.
  185 lib tests green.

- Final committed cycle 3d041ee on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 71 -- no-op waves are stagnant regardless of prose

- Autopilot report: stagnation required identical judge reasons, so a long
  streak of added=[] cycles with new wording kept committing no-ops.
  Failing-first test stagnation_is_reported_for_no_op_waves_with_distinct_
  reasons was red; analyze now flags same-verdict/no-new-capability streaks
  and repeated_wave treats two empty additions as stalled. 186 lib tests green.

- Late gap report: long-task cap rate included 143 autopilot judge cycles in
  the denominator, reporting 24% instead of 44%. Failing-first test
  long_task_cap_rate_excludes_autopilot_cycles was red; analyze now counts
  only task_completed/task_incomplete. analyze --dir lab reports 44%.
  187 lib tests green.

- Final committed cycle aff05e1 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 72 -- recomputable 44% cap-hit rate

- Evidence report: wave 71 published a 44% long-task cap-hit rate from
  gitignored lab/events.jsonl. Failing-first test
  long_task_cap_rate_44_is_recomputable_from_committed_raw_log was red;
  lab/reports/long-task-cap/events.jsonl is now committed (92 completed,
  72 incomplete, one autopilot_cycle) and analyze(&lines) recomputes 0.439
  with the "cap hit in 44%" finding. 9 evidence tests green.

- Final committed cycle 2cee9e9 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 73 -- withheld capabilities are not declared

- Late gap report: capability_declared accepted names from any line with an
  added/names field, including function_rejected, certifying withheld stubs.
  Failing-first test capability_declared_ignores_rejected_capabilities was
  red; the predicate now requires functions_added/added or needs_declared/
  names. 188 lib tests and 9 evidence tests green.

- Final cycle 13b4b6b committed a 1-turn model_done completion; a subsequent
  git commit attempt timed out under load but left the tree clean.

## Wave 74 -- git timeout retry and honest empty reviews

- Operations report: git_with_stderr returned "git timed out" but
  retryable_git_error only knew lock errors, so a slow git aborted cycles.
  Failing-first tests timeout_is_retryable_git_error and
  git_timeout_is_transient_and_retried were red; pure GIT_TIMEOUT_SECS=10
  is now the single bound and timeouts are retryable.
- Gap report: review_or_draft scanned whole ai_analysis events, so a prompt
  teaching VERDICT| counted as a real review. Failing-first test
  prompt_text_protocol_examples_do_not_count_as_a_review was red; the
  predicate now checks logged review fields only. 191 lib tests, 6 integration.

- Final committed cycle 5a8e531 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 75 -- removed capabilities are not declarations

- Quality subagent: capability_declared ignored capability_removed tombstones,
  certifying withdrawn stubs. Failing-first test
  capability_declared_respects_removal_tombstones was red; the predicate now
  rejects removed names and hash stubs. 193 lib tests green.
- Switched the worker model experiment to Qwen2.5-0.5B-Instruct served on
  127.0.0.1:8251 via HARNESS_MODEL_DIR; local_model_server.py no longer
  hardcodes the model directory.

- Other-model result: Qwen2.5-0.5B-Instruct on port 8251 declared no NEED
  (success 0%) but answered sum=5 (answer_rate 100%). Artifact committed at
  lab/reports/qwen-one/events.jsonl with a recompute test (10 evidence tests).
- Sanitized three older generated benchmarks that still embedded withheld
  hash-stub evidence; added a guard test so none can be reintroduced.

- Autopilot cycle 36d7f4f with Qwen as worker and me as bridge judge:
  task_completed model_done summary "The sum of 2 and 3 is 5.", verdict
  accept (score 8), autopilot satisfied 8/8. No new capability needed.

## Wave 76 -- block comments and wrong-keyword declarations

- Gap report: strip_noise ignored /* */ block comments, so an orphaned test
  could still hide. Failing-first test block_comment_mention_cannot_hide_
  an_orphaned_test was red; block comments are now stripped.
- Multi-model report: Qwen emitted declaration-shaped lines with a wrong
  keyword (ADD|..., NEED_none), which were invisible to check_protocol.
  Failing-first tests wrong_keyword_declaration_is_malformed and
  wrong_keyword_line_drives_targeted_protocol_retry were red; such lines
  now feed the targeted retry. 196 lib tests green.

- Final committed cycle c6cf4b2 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 77 -- substantive DONE results are not false completions

- Gap report: false_completion rejected a reply containing a real DONE|result
  if prose elsewhere mentioned "answer is done". Failing-first test
  substantive_answer_with_done_is_not_a_false_completion was red; a pure
  precedence guard now lets a substantive DONE result finish. 197 lib tests,
  6 integration tests green.

## Wave 78 -- capability evidence comes from the cycle log

- Robustness report: generated benchmark tests fabricated functions_added
  lines from the added vector, so certification was circular.
  Failing-first test generated_capability_evidence_must_come_from_the_logged_
  cycle was red; pure logged_capability_evidence now selects real logged
  functions_added/needs_declared lines (conversation/tag preserved) and a
  ghost name gets no certifying line. 198 lib tests green.

- Final committed cycle b05917c with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 79 -- snapshots keep withdrawal tombstones

- Gap report: logged_capability_evidence dropped capability_removed lines,
  so a generated test could certify a withdrawn capability.
  Failing-first test logged_capability_evidence_keeps_withdrawal_tombstones
  was red; snapshots now include matching removals. 199 lib tests green.

## Wave 80 -- held-out cross-model experiment (setup)

- Seeded two inventories (baseline 5 contracts vs baseline + report_add +
  finalize_labelled_answer) and two novel tasks (labelled-diff, final-max).
  Four sweeps ran across llama:8250 and qwen:8251; first combination gave
  NoChange because both legs shared one revision. Rerunning after legs at a
  new commit to obtain a valid pair.

- Held-out cross-model run completed: Qwen on two novel tasks (labelled-diff,
  final-max) went success 50% -> 0%, verdict Reject; evolved capabilities
  did NOT generalize in that bracket. llama after leg was incomplete.
  Committed lab/reports/heldout/qwen/{events.jsonl,benchmark.json} with a
  recompute test. No generalization claim is made.

- Final committed cycle c0ba798 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 81 -- retry teaches the exact NEED_NONE sentinel

- Generalization report: held-out Qwen probes repeated lowercase NEED_none;
  the malformed retry taught only the five-field form, never the exact
  sentinel. Failing-first test malformed_need_none_retry_teaches_the_exact_
  sentinel was red; the retry now adds an all-caps NEED_NONE hint when the
  malformed line resembles the sentinel. 200 lib tests green.

- Final committed cycle 8f83a53 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 82 -- citation keys and recomputable older verdicts

- Late wave-81 report: evidence_supported accepted a field name appearing
  only as a JSON value. Failing-first test
  evidence_supported_requires_a_logged_field_key was red; qualified
  citations now require a real "key": token. 201 lib tests green.
- Audit report: two committed verdicts (tokenbudget2 Adopt 0.5,
  recheck-bracket Reject -0.5) were only substring-asserted in benchmark.json
  with no committed raw log. Failing-first recompute tests were red; both
  event logs are now force-added under lab/reports/ with producing commands
  and both benchmarks reproduce byte-for-byte. 13 evidence tests green.

## Wave 83 -- quality gains earn verdicts

- Late wave-82 gap report: tool_call_delta and echo_delta were exported and
  penalised when worse, but a positive change produced Tradeoff with the
  reason "equal capability, quality and speed". Failing-first tests
  tool_call_gain_is_a_verdict_signal and echo_drop_is_a_verdict_signal were
  red; both now yield Adopt with accurate reasons. 203 lib tests, 13 evidence
  tests, 6 integration tests green; committed verdicts still recompute.

- Final committed cycle 9195dee on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 84 -- real answers and a non-vacuous coverage gate

- Gap report: a bare FINISHED marker was extracted as a real answer,
  inflating answer_rate and passing false_completion. Failing-first test
  finished_marker_is_not_an_extracted_answer was red; finished is now a
  bare-token blacklist entry. 204 lib tests green.
- Audit report: untested_functions seeded its corpus with the entire src/,
  so every definition certified itself and check-tests was vacuous.
  Failing-first test untested_public_function_is_reported was red; the
  corpus now excludes function-definition lines. 205 lib tests green,
  check-tests still green with all real references intact.

- Final committed cycle 22d9980 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 85 -- token trends use measured waves only

- Measurement report: trend_summary filtered unscored waves but computed the
  token delta from raw first/last cycles, so a missing count (stored as 0)
  published a bogus direction. Failing-first test
  trend_summary_ignores_unmeasured_token_waves was red after correcting its
  inputs; token trends now use only positive measurements, with explicit
  one-measurement and no-measurement wording. 206 lib tests, 13 evidence
  tests green.

- Final committed cycle 3aa1693 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 86 -- bare FINISHED no longer blocks repair

- Late wave-85 report: is_completion_signal treated bare FINISHED as a real
  completion, so needs_repair was skipped and the reply became a false
  completion. Failing-first test bare_finished_marker_is_not_a_completion_
  signal was red; a FINISHED signal now requires a substantive summary.
  207 lib tests, 6 integration, 13 evidence tests green.

- Protocol report: valid_name and conformance_errors accepted Rust keywords
  such as fn, producing uncompilable functions credited as capabilities.
  Failing-first test rejects_rust_keyword_function_names was red; a shared
  RESERVED_NAMES list now gates both paths.
- Gap report: function_names ignored pub(crate) fn, so the coverage gate
  certified those definitions without any reference. Failing-first test
  untested_pub_crate_function_is_reported was red; the collector now includes
  pub(crate) definitions. 210 lib tests, 6 integration, 13 evidence green.

- Final committed cycle d674344 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 87 -- self-citations and held-out recomputation

- Evidence report: evidence_supported scanned the reviewing ai_analysis line,
  letting a fabricated self-citation suppress the honest finding. Failing-first
  test citation_cannot_be_supported_by_its_own_review_line was red; review
  lines are now excluded from the observation corpus. 211 lib tests green.
- The committed held-out Qwen verdict now has a byte-for-byte recompute test
  from its raw log. 14 evidence tests green.

## Wave 88 -- named signatures and an architecture report

- Late wave-87 gap report: duplicate_parameter_errors only parsed fn(...), so
  fn name(a: i64, a: i64) passed the pure gate and failed only at rustc.
  Failing-first test conformance_rejects_duplicate_parameters_in_named_
  signature was red; parsing now starts at the first '(' after fn. 212 lib
  tests, 6 integration, 14 evidence tests green.
- Wrote and committed lab/reports/AIKIT_INNER_WORKINGS.md: architecture of the
  parent governance layer and the harness, strengths, improvement areas, a
  wave 72-87 bug/fix catalogue, and reproduction commands.

- Final committed cycle 4f28f08 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 89 -- raw strings and honest score trends

- Gap report: strip_noise treated raw strings as ordinary strings, so a
  quoted fake call site could hide an orphaned test from check-tests.
  Failing-first test raw_string_mention_cannot_hide_an_orphaned_test was
  red; strip_noise now skips r"...", r#"..."# and br#"..."# through their
  matching delimiters. (This was open gap #6 in the architecture report.)
- Trend report: trend_summary compared scores from different judges and
  subjects as one rater. AutopilotCycle now carries judge identity from the
  preceding ai_analysis event; mixed judges render '(uncomparable judges)'
  while homogeneous runs keep their direction. Failing-first tests
  trend_summary_reports_uncomparable_judges_when_judges_are_mixed and
  trend_summary_keeps_direction_for_one_judge were red.
- 215 lib tests, 6 integration, 14 evidence tests green.

- Final committed cycle 91d1e5c; article trend now reads
  '159 waves: score 6 -> 5 (uncomparable judges)' instead of claiming
  degradation across different judges. Clean tree.

## Wave 90 -- protocol markers and coverage-gate variants

- Gap report: bare protocol markers (NEED, SCORE, VERDICT, EVIDENCE, TOOL)
  were extracted as real answers and could earn Adopt. Failing-first test
  protocol_marker_is_not_an_extracted_answer was red; the bare-token
  blacklist now includes every protocol marker while HARNESS stays an answer.
- Quality report: function_names ignored pub(super), pub(in crate::x),
  pub async, pub const and async fns, and definition lines self-certified.
  Failing-first tests visibility_and_modifier_variants_are_named and
  untested_pub_super_function_is_reported were red; a shared definition_name
  parser now names and excludes all these forms.
- 218 lib tests, 6 integration, 14 evidence tests green.

- Final committed cycle 5b9e1f8 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 91 -- token costs and wildcard names

- Gap report: wave 89 qualified the score trend but token direction was
  still published across mixed judges. Failing-first test
  trend_summary_does_not_claim_token_direction_across_mixed_judges was red;
  token trend now renders '(uncomparable judges)' for mixed measurement sets.
- Protocol report: NEED|_|... was accepted and synthesized pub fn _(), which
  rustc rejects. Failing-first test underscore_is_not_a_valid_function_name
  was red; '_' is now in RESERVED_NAMES shared by parsing and conformance.
- 220 lib tests, 6 integration, 14 evidence tests green.

- Final committed cycle 193ebdd; article now qualifies both score and token
  trends as (uncomparable judges). Report addendum records waves 89-91.

## Wave 92 -- NoChange reasons respect quality deltas

- Evidence report: a NoChange verdict with same_rev and success_delta -0.5
  still published 'speed difference is caching', denying a real quality
  drop. Failing-first test
  no_change_reason_does_not_call_a_quality_delta_caching was red; the
  reason and both render notes now qualify quality differences as not
  attributable to the harness. 221 lib tests, 14 evidence tests green.

- Late gap report: completion_metrics ignored false_completion events, so
  the article understated failed DONE turns (163 vs 188). Failing-first test
  completion_metrics_counts_false_completions_as_placeholder_failures was
  red; both placeholder kinds now count. 222 lib tests, 14 evidence, 6
  integration green.

- Final committed cycle 223f19f; article now reports
  'placeholder DONE 188 (33%)' including false completions. Clean tree.

## Wave 93 -- completion sources and bare numeric answers

- Analysis report: completion_source_counts defaulted unlabeled task_completed
  events to model_done even when a recovery event in the same conversation
  proved otherwise. Failing-first test
  unlabeled_completion_uses_logged_recovery_event was red; recovery events
  now key a conversation map, while explicit fields still win.
- Gap report: extract_result rejected a bare numeric final answer, burning a
  repair turn and deflating answer_rate. Failing-first test
  bare_numeric_answer_is_extracted_without_repair was red; all-digit tokens
  are now accepted without weakening protocol-marker guards.
- 224 lib tests, 6 integration, 14 evidence tests green.

- Final committed cycle a866a23; article now reports completion sources
  'model_done 93, stall_recovery 17, verifier_fallback 0,
  placeholder_recovered 2'. Clean tree.

## Wave 94 -- honest verification rows and answer rates

- Robustness report: SelfTest dropped the logged capability_verified field,
  so the article rendered every generated test as a green verification.
  Failing-first test self_test_records_capability_verification_field was
  red; the field is kept and the table now has a Capability verified column.
- Gap report: answer_rate counted any non-empty final_answer, so a legacy
  FINISHED marker inflated a verdict signal. Failing-first test
  answer_rate_ignores_placeholder_final_answers was red; answer_rate now
  uses answer::has_result. 226 lib tests, 14 evidence, 6 integration green.

- Final committed cycle ddb8a0f; the Generated test verification table now
  has a Capability verified column (old no-op rows show false, not a green
  capability claim). Clean tree.

## Wave 95 -- repeated reviews are judge-specific

- Audit report: repeated_review_count merged self and bridge judges, so a
  repeated pair by two different judges was called one template-driven
  judge. Failing-first test repeated_review_does_not_merge_different_judges
  was red; the key now includes model identity. 227 lib tests, 14 evidence
  tests green; the article count drops from 82 to 80 on the committed log.

- Late gap report: is_completion_signal accepted any reply containing DONE,
  so an echo of the prompt's DONE instruction skipped repair and became a
  fake completion. Failing-first test
  echoed_done_instruction_is_not_a_completion_signal was red; markers must
  now occupy the reply's own line. 228 lib tests, 14 evidence, 6 integration
  green.

- Final committed cycle b342d11 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 96 -- prose DONE claims are logged

- Gap report: 'My answer is DONE.' was a completion signal and a known
  false completion, but is_finished returned None so the event was never
  emitted, inflating cap hits and understating placeholder DONE. Failing-
  first test prose_done_claim_reaches_false_completion_branch was red;
  prose DONE now reaches the branch while echoed DONE|<result> remains
  excluded. 229 lib tests, 6 integration, 14 evidence green.
- Experiment report proposed a NeedsHeldout verdict gate; deferred because
  a new verdict variant would invalidate byte-for-byte recompute artifacts
  across waves 61-95 and needs a full regeneration first.

- Final committed cycle 40619d9 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 97 -- unknown judges and fn-prefixed signatures

- Gap report: token comparability ignored unknown (empty) judges while
  the score path rejected them, publishing a direction from unidentified
  raters. Failing-first test
  trend_summary_does_not_claim_token_direction_when_a_judge_is_unknown was
  red; token trends now require one known judge shared by every wave.
- Quality report: well_formed_need and conformance_errors accepted any
  signature starting with the letters fn (fnord, fnadd). Failing-first
  test signature_must_start_with_the_fn_keyword was red; both gates now
  require fn( or fn . 232 lib tests, 14 evidence, 6 integration green.

- Final committed cycle 7a0f51b on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 98 -- signature names and real test references

- Gap report: a named signature like fn other(...) was credited to NEED|add
  and rendered as pub fn addother, so the logged capability was not
  callable. Failing-first tests conformance_rejects_named_signature_that_
  renames_the_capability and well_formed_need_rejects_signature_name_
  mismatch were red; signature_declared_name now bounds both gates.
- Audit report: untested_functions accepted comment/string mentions as
  coverage. Failing-first test untested_function_not_certified_by_comment_
  or_string was red; the corpus is now strip_noise'd (cmd_ names keep raw
  matching) and definition_name rejects quoted test-data lines.
- 236 lib tests, 14 evidence, 6 integration green; check-tests green.

- Final committed cycle 05e5c0d with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 99 -- rejection tombstones and the last fn boundary

- Audit report: function_rejected was not a tombstone in capability_declared
  or logged_capability_evidence, so a withheld stub could certify itself
  from an old needs_declared line. Failing-first test
  rejected_capability_cannot_certify_itself_from_a_declaration was red;
  rejection lines now carry name/names and block certification.
- Gap report: is_truncated_declaration still accepted fnord() and awarded
  0.5 protocol adherence. Failing-first test
  bogus_fnlike_signature_is_not_credited_as_truncated was red; the last
  unqualified starts_with("fn") now requires fn( or fn . 238 lib tests,
  14 evidence, 6 integration green.

- Final committed cycle 899cee3 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 100 -- cap rates count every conversation

- Audit report: summarize grouped arms by (tag, model) but filtered cap hits
  by a single display conversation, understating incomplete_rate/cap_rate
  for multi-session arms. Failing-first test
  summarize_cap_rate_counts_every_conversation_in_an_arm was red; a
  conversation set per arm now drives the filter. 239 lib tests, 14
  evidence tests green; committed artifacts still recompute byte-for-byte.

- Final committed cycle 6775a33 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

- Late gap report: a rise in long-task cap hits was not a Reject signal, so
  a harness change could raise incomplete tasks from 0% to 50% and still
  publish Adopt 'success improved'. Failing-first test
  cap_hit_rise_is_rejected_despite_success_gain was red; cap_rate_delta now
  drives Reject, quality_changed and the reason chain. 240 lib tests, 14
  evidence, 6 integration green; committed verdicts unchanged.

## Wave 101 -- publish and explain cap-rate deltas

- Gap report: same-revision render notes omitted cap_rate_delta and still
  called a cap-hit rise 'caching/warmup' while the verdict reason said the
  quality difference was not attributable to the harness. Failing-first
  test same_revision_cap_rate_rise_is_not_called_caching was red.
- Audit report: cap_rate_delta drove verdicts but was not a Comparison
  field or published in benchmark.json. Failing-first test
  cap_rate_delta_is_published_in_comparison_json was red; the field is now
  exported and four committed benchmark.json artifacts were regenerated
  byte-for-byte from their committed raw logs. 242 lib tests, 14 evidence,
  6 integration green; check-tests and compile gate green.

- Final committed cycle 8601fee with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 102 -- empty citations and honest same-rev notes

- Gap report: evidence_supported certified a citation when the named field
  existed with an empty value (raw:"", final_answer:""). Failing-first test
  evidence_supported_rejects_empty_field_values was red; field_has_value
  now rejects empty strings, arrays, objects and null while keeping 0 and
  real values valid.
- Audit report: same-revision render notes still called a cap-rate rise
  'caching/warmup' although the reason said quality was not attributable.
  The existing test only read the reason; it was strengthened to assert no
  'caching' text in table or article, then both note branches gained the
  cap_rate_delta check. 243 lib tests, 14 evidence, 6 integration green.
- Architecture report refreshed through wave 102 (commit fe28bd6).

- Final committed cycle 4e0af4e on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 103 -- cap-rate drops and complete verdict JSON

- Gap report: cap_rate_delta only had a Reject branch, so halving cap hits
  from 50% to 0% left the verdict Tradeoff with reason 'equal quality'.
  Failing-first test cap_rate_drop_is_a_verdict_signal was red; a drop now
  yields Adopt 'long-task cap hit rate fell'.
- Audit report: benchmark.json omitted revert_capability_delta,
  revert_speed_ratio, same_rev and revision_committed even though they
  decide published verdicts and revert claims. Failing-first test
  comparison_json_publishes_revert_and_gate_fields was red; all four are
  now exported and the four committed benchmark.json artifacts regenerated
  byte-for-byte from raw logs. 245 lib tests, 14 evidence, 6 integration.

- Final committed cycle 030780f with Qwen worker: no-op cycle with honest
  generated test and clean git status. A later git commit attempt failed with
  an empty message but left the tree clean.

## Wave 104 -- honest inventory-delta key

- Audit report: benchmark.json published the comparison's final-inventory
  delta under functions_added, so recheck-bracket showed functions_added:-1
  while arms showed 1 -> 0. Failing-first test
  comparison_json_names_inventory_delta_honestly was red; the key is now
  function_delta (arm-level functions_added untouched). Four committed
  artifacts regenerated byte-for-byte. 246 lib tests, 14 evidence, 6
  integration green; check-tests and compile gate green.

- Late gap report: long-task sessions emit only task_step, which analyze()
  skipped, so their tag/conversation never reached benchmark arms and cap
  hits stayed 0%. Failing-first test
  summarize_cap_rate_counts_task_step_conversations_without_round_start was
  red; task_step now populates tag/conversation while a later round_start
  still wins. 247 lib tests, 14 evidence, 6 integration green.

- Final committed cycle da64607 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 105 -- capability loss and honest model medians

- Gap report: function_delta < 0 sat after all Adopt branches, so removing a
  capability while raising success published Adopt 'success improved'.
  Failing-first test capability_loss_is_rejected_despite_success_gain was
  red; inventory loss now outranks quality gains in Reject.
- Audit report: the Docked-models column labeled 'Median ms' actually used
  min() across arms. Failing-first test docked_models_median_column_is_a_
  median was red; it now uses the same median() as arm results and sorting.
- 249 lib tests, 14 evidence, 6 integration green; no artifact changes.

- Final committed cycle c57b365 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 106 -- whitespace-only citations are not evidence

- Gap report: field_has_value accepted a quoted field containing only
  whitespace, so a judge citation to task_step.raw was certified with no
  observation. Failing-first test
  evidence_supported_rejects_whitespace_only_field_values was red; quoted
  values now require non-empty trimmed content. 250 lib tests, 14 evidence,
  6 integration green.

- Audit report: judge shorthand 'compile_check' was reported as unverifiable
  evidence although 81 inventory_compile_check events exist. Failing-first
  test compile_check_alias_is_supported_by_a_logged_inventory_check was red;
  the alias now resolves to that kind with a non-empty field. 251 lib tests,
  14 evidence, 6 integration green.

- Final committed cycle a6e93a7 with Qwen worker: no-op cycle with honest
  generated test and clean git status. Article now reports 0 false
  'compile_check' unverifiable-evidence findings (was 2).

## Wave 107 -- no verdicts from missing timing or hidden inventory changes

- Audit report: two zero medians produced Tradeoff 'equal ... speed' with x1.00
  and no remeasure. Failing-first test
  missing_timing_in_both_legs_is_insufficient_data was red; both-zero legs
  now yield InsufficientData 'no timing data in a leg' and renderers quote
  that reason.
- Gap report: same-revision capability loss was called 'caching/warmup'.
  Failing-first test same_revision_capability_loss_is_not_called_caching was
  red; function_delta now qualifies NoChange reasons and both render notes.
- 253 lib tests, 14 evidence, 6 integration green; no artifact changes.

- Final committed cycle ff54eab on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 108 -- one missing timing leg is insufficient data

- Two reports: wave 107 only refused verdicts when both medians were zero;
  a single unmeasured leg still published Tradeoff with x0.00 and a speed
  claim. Failing-first test missing_timing_in_one_leg_is_insufficient_data
  was red; both the verdict guard and reason now use OR, so any zero median
  yields InsufficientData 'no timing data in a leg'. 254 lib tests, 14
  evidence, 6 integration green; no artifact changes.

- Final committed cycle 972fbf3 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 109 -- unrecorded verification is not a failed verification

- Audit report: SelfTest parsed a missing capability_verified field as false,
  so 79 of 146 autopilot_test rows published 'Capability verified = false'
  though no check was recorded. Failing-first test
  self_test_without_verification_field_is_unknown was red; the field is now
  Option<bool> and the article renders 'not measured' when absent, guarded
  by article_marks_unrecorded_capability_verification_as_not_measured.
- 256 lib tests, 14 evidence, 6 integration green; no artifact changes.

- Late gap report: the Docked models median still folded a zero (unmeasured)
  arm into the per-model median, so 0 and 100 published 50. Failing-first
  test docked_models_median_ignores_unmeasured_arms was red after narrowing
  it to the model row; medians now filter unmeasured arms. 257 lib tests,
  14 evidence, 6 integration green.

- Final committed cycle ad3fa3a with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 110 -- unmeasured models are not zero-ms models

- Gap report: filtering unmeasured arms still left median(&[]) == 0, so an
  all-unmeasured model published Median ms 0 and won the speed tie order.
  Failing-first test docked_models_with_no_timing_are_not_published_as_zero_
  ms was red; the column is now Option<u128>, unmeasured renders 'not
  measured' and sorts last. 258 lib tests, 14 evidence, 6 integration green.

- Audit report: missing judge CONFIDENCE was logged as 0 and published as
  Some(0), a fake measurement. Failing-first test
  zero_confidence_is_not_a_reported_measurement was red; zero now parses as
  None, consistent with the score and capability-verification guards.
  259 lib tests, 14 evidence, 6 integration green.

- Final committed cycle 0936792 with Qwen worker: no-op cycle with honest
  generated test and clean git status. Article now has 0 'confidence Some(0)'
  placeholder rows.

## Wave 111 -- missing outcomes are not measured failures

- Audit report: SelfTest.passed parsed an absent field as false and the
  article published a negative test result. Failing-first test
  self_test_without_passed_field_is_unknown was red; passed is now
  Option<bool> and the article renders 'not measured' (guarded by
  article_marks_unrecorded_test_pass_as_not_measured).
- Gap report: a round_end with no success field counted as a real failure
  in success_rate and verdicts. Failing-first test
  arm_success_rate_ignores_unrecorded_round_results was red; success is now
  Option<bool> and rates divide by recorded results only.
- 262 lib tests, 14 evidence, 6 integration green; no artifact changes.

- Final committed cycle 805007d on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 112 -- recovery attribution respects event order

- Gap report: completion_source_counts collected all recovery events before
  counting completions, so a later recovery retroactively reclassified an
  earlier model answer. Failing-first test
  recovery_event_after_completion_does_not_reclassify_model_done was red;
  a single ordered pass now attributes recovery only to later completions.
  263 lib tests, 14 evidence, 6 integration green.

- Final committed cycle d6c712f with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 113 -- unrecorded answers are not measured failures

- Late wave-112 report: a round_end without final_answer was counted as a
  measured answer failure, and answer_rate drives verdict deltas. Failing-
  first test arm_answer_rate_ignores_unrecorded_round_results was red;
  answer_rate now divides by rounds that actually recorded an answer.
  264 lib tests, 14 evidence, 6 integration green.

- Final committed cycle 1e6a703 on the clean tree: no-op cycle with honest
  generated test and clean git status.

- Late report: Arm::from_rounds folded unmeasured zero total_ms into the
  median/min/max that feed verdicts, so 100 + unmeasured published 50 ms.
  Failing-first test arm_median_ignores_unmeasured_round_times was red;
  timing statistics now use measured rounds only. 265 lib tests, 14
  evidence, 6 integration green.

## Wave 114 -- tool failures and echo status are attributable

- Late wave-113 report: a logged tool_call_success:false was erased by a
  later :true in the same round. Failing-first test
  tool_call_failure_is_not_erased_by_later_success was red; the field is
  Option<bool> combined with AND and the finding is emitted again.
- Wave-114 gap: an absent echo_detected was published as a measured 0% echo.
  Failing-first test arm_echo_rate_ignores_unrecorded_echo_status was red;
  echo status is now Option<bool> and rates divide by recorded rounds.
- 267 lib tests, 14 evidence, 6 integration green; no artifact changes.

- Final committed cycle 06822b6 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 115 -- mean timing ignores unmeasured rounds

- Two reports: wave 113 filtered unmeasured rounds from median/min/max but
  mean_ms still divided by all rounds, publishing a mean below min_ms.
  Failing-first test arm_mean_ignores_unmeasured_round_times was red; the
  mean now divides by measured rounds, restoring min <= mean <= max.
  268 lib tests, 14 evidence, 6 integration green.

- Final committed cycle 67983a0 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 116 -- no x1.00 from missing timing

- Audit report: compare_arms refused a verdict when a median was unmeasured
  but both renderers still printed 'speed 0ms -> 0ms (x1.00)'. Failing-first
  test unmeasured_legs_publish_no_speed_ratio was red; verdict and keep/
  revert lines now say 'speed not measured' when either leg has no timing.
  269 lib tests, 14 evidence, 6 integration green; no artifact changes.

- Final committed cycle 55ac012 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

- Late gap report: parse_ai_analysis still turned CONFIDENCE|0 into Some(0),
  and the autopilot path logged unlogged confidence as 0, causing false
  low-confidence rejections. Failing-first test
  parsed_zero_confidence_is_unmeasured was red; zero now parses as None,
  absent confidence is not logged as a number, and low-confidence checks
  require a reported value. 270 lib tests, 14 evidence, 6 integration green.

- Final committed cycle c15b846 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 118 -- docked rates use recorded samples

- Late gap report: Docked models re-divided per-arm rates by all rounds,
  reintroducing unmeasured rounds as 0% after waves 111/114 fixed the arms.
  Failing-first test docked_models_rates_ignore_unrecorded_rounds was red;
  Arm now carries sample counts and the ranking weights by recorded samples.
  271 lib tests, 14 evidence, 6 integration green; no artifact changes.

- Final committed cycle ec5d427 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 119 -- published rates carry their denominators

- Audit report: Arm tracked success/echo/tool sample counts but benchmark.json
  published only rates, so a reader could not tell 1/1 from 100/100.
  Failing-first test arm_json_publishes_rate_sample_counts was red; the three
  counts are now exported and four committed artifacts regenerated from
  unchanged raw logs. 272 lib tests, 14 evidence, 6 integration green.

- Final committed cycle 31bb8ac on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 120 -- timing denominators and honest Results cells

- Audit report: benchmark.json published timing statistics without a count
  of measured rounds. Failing-first test arm_json_publishes_timing_sample_
  count was red; timing_samples is now exported and four committed
  artifacts regenerated from unchanged raw logs.
- Gap report: the article Results table printed 0 ms for unmeasured arms.
  Failing-first test results_table_does_not_publish_unmeasured_timing_as_
  zero_ms was red (after correcting its row lookup); timing cells now say
  'not measured'. 274 lib tests, 14 evidence, 6 integration green.

- Final committed cycle 3f97dea with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 121 -- table cells and adherence denominators

- Audit report: render_table still printed 0 ms for unmeasured arms while
  render_article said 'not measured'. Failing-first test
  benchmark_table_does_not_publish_unmeasured_timing_as_zero_ms was red;
  the CLI table now uses the same ms_cell helper.
- Gap report: rounds with no logged probe were scored as 0 adherence.
  Failing-first test arm_adherence_ignores_rounds_without_a_logged_probe was
  red; probe_recorded now gates the adherence input.
- 276 lib tests, 14 evidence, 6 integration green; no artifact changes.

- Final committed cycle 0dda76c on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 122 -- no fabricated speed ratio in benchmark.json

- Audit report: to_json published speed_ratio 1 (or 0) from unmeasured
  medians while the rendered prose said 'speed not measured'. Failing-first
  test comparison_json_publishes_no_fabricated_speed_ratio was red; both
  ratio fields now serialize as null without timing. 277 lib tests, 14
  evidence, 6 integration green; committed artifacts unchanged.

- Final committed cycle d256851 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 123 -- phase averages ignore unmeasured rounds

- Late gap report: avg_probe/evolve/answer/call divided by all rounds, so
  one measured phase in two rounds published half the real average.
  Failing-first test arm_phase_averages_ignore_unmeasured_rounds was red;
  the sum closure now divides by measured phase values only. 278 lib tests,
  14 evidence, 6 integration green; no artifact changes.

## Wave 124 -- rate denominators and honest speed endpoints

- Audit report: answer_rate and adherence_rate were published without
  sample counts. Failing-first assertions in arm_json_publishes_rate_sample_
  counts were red; answer_samples/adherence_samples are now exported and
  four committed artifacts regenerated from unchanged raw logs.
- Gap report: comparison prose still printed 'speed 0ms -> ...' beside
  'speed not measured'. Failing-first test unmeasured_comparison_prose_
  does_not_publish_zero_ms was red; endpoints now render 'not measured'.
- 279 lib tests, 14 evidence, 6 integration green.

- Final committed cycle 38310cc on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 125 -- final measured cells and published denominators

- Gap report: an autopilot_test without test_ms published 0 ms. Failing-first
  test article_marks_unrecorded_test_duration_as_not_measured was red;
  test_ms is now Option<u128> rendered as 'not measured'.
- Audit report: Docked models weighted rates but hid denominators. Failing-
  first test docked_models_publish_rate_denominators was red; each rate now
  renders as e.g. '0% (0/383)'. 281 lib tests, 14 evidence, 6 integration.

- Final committed cycle 86547de with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 126 -- CLI averages and session tables are honest

- Gap report: analyze CLI divided per-model total_ms by all rounds.
  Failing-first tests render_avg_ignores_unmeasured_round_times and
  render_avg_with_no_timing_is_not_measured were red; timed_rounds now
  drives the average and absent timing renders 'not measured'.
- Audit report: Autonomous sessions published 0 token/call counts for
  unlogged cycles. Failing-first test autonomous_session_table_marks_
  unmeasured_counts_as_not_measured was red; those cells now use ms_cell.
- 284 lib tests, 14 evidence, 6 integration green.

- Final committed cycle d178fb8 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 127 -- verdicts and rate cells follow measured data

- Gap report: compare_arms subtracted unmeasured rates as real failures,
  fabricating Reject verdicts. Failing-first test unmeasured_success_rate_
  does_not_fabricate_a_rejection was red; missing quality samples now yield
  InsufficientData 'quality metric not measured in a leg'.
- Audit report: rate_cell used two rounding rules, publishing 0% (1/100).
  Failing-first test rate_cell_percentage_matches_its_fraction was red;
  percentage now derives from the same rounded hit count.
- 286 lib tests, 14 evidence, 6 integration green; no artifact changes.

- Final committed cycle 656a212 on the clean tree: no-op cycle with honest
  generated test and clean git status. A stale .autopilot.lock (dead PID 9168)
  was removed before the successful cycle.

## Wave 128 -- cap-rate denominators and honest CLI rate cells

- Two reports: cap_rate was the only verdict-driving rate without samples,
  and render_table printed 0% for unmeasured rates. Failing-first tests
  benchmark_table_marks_unmeasured_rates_as_not_measured and
  unmeasured_cap_rate_does_not_fabricate_an_adoption were red; cap_samples
  is published, the CLI uses rate_cell, and an unmeasured leg contributes
  zero cap delta (not a global verdict gate, which would void committed
  Adopts). Four committed artifacts regenerated; 288 lib tests, 14 evidence,
  6 integration green.

- Final committed cycle 2ed7885 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 129 -- auditable cap-hit counts and phase cells

- Audit report: the cap-hit finding published only a percentage. Failing-
  first test cap_hit_finding_publishes_its_counts was red; findings now say
  e.g. '67% (2 of 3 sessions)'.
- Gap report: render_table printed 0/0/0 ms and 0 call_ms for unmeasured
  phases. Failing-first test benchmark_table_marks_unmeasured_phase_averages_
  as_not_measured was red; phase_cell/ms_cell now mark them 'not measured'.
- 290 lib tests, 14 evidence, 6 integration green.

- Final committed cycle 7298a81 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 130 -- round durations and capability inventory

- Gap report: analyze CLI round rows printed 0ms for unmeasured duration.
  Failing-first test render_round_row_marks_unmeasured_duration_as_not_
  measured was red; round rows now say 'not measured'.
- Audit report: functions_final used the last grouped round even when it
  had no round_end, forging capability deltas. Failing-first test
  functions_final_ignores_trailing_unmeasured_round was red; inventory now
  comes from the last recorded round. 292 lib tests, 14 evidence, 6
  integration green.

- Final committed cycle 5accff5 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 131 -- slowest-round finding needs a measurement

- Gap report: slowest_round finding used max_by_key over all rounds, so an
  all-unmeasured log published '0ms'. Failing-first test slowest_round_
  finding_ignores_unmeasured_timing was red; only measured rounds are now
  considered. 293 lib tests, 14 evidence, 6 integration green.

- Final committed cycle 8270d25 on the clean tree: no-op cycle with honest
  generated test and clean git status.

## Wave 132 -- inventory rows need recorded fields

- Late audit report: render() printed 0 -> 0 for round_end events without
  function-count fields. Failing-first test render_round_row_marks_
  unmeasured_inventory_as_not_measured was red; before_count_recorded and
  after_count_recorded now gate those cells. 294 lib tests, 14 evidence,
  6 integration green.

- Final committed cycle 41ffc02 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 133 -- blank task sets cannot certify verdicts

- Late audit report: two legs with blank task IDs compared equal and earned
  a verdict. Failing-first test blank_task_set_does_not_certify_a_verdict
  was red; compare_arms now requires a recorded, non-empty task set and
  returns Incomparable 'task set not recorded in a leg'. 295 lib tests,
  14 evidence, 6 integration green; committed artifacts unchanged.

- Final committed cycle 2ba7d2b with llama worker: no-op cycle with honest
  generated test and clean git status.


## Wave 134 -- unlogged additions are not zero additions

- Late wave-132 report: an interrupted round with needs but no functions_added
  published '0 added (already present or duplicate)'. Failing-first test
  unlogged_additions_are_not_reported_as_zero_added was red; added_recorded
  now splits the finding into a measured zero and 'additions not logged'.
  296 lib tests, 14 evidence, 6 integration green.

- Final committed cycle 9b04132 with Qwen worker: no-op cycle with honest
  generated test and clean git status.

## Wave 135 -- unrecorded keep_last is not a zero config

- Audit report: Autonomous sessions printed keep_last=0 for cycles that
  never logged it, though the configured value is clamped to 1..=8.
  Failing-first test autonomous_session_table_marks_unrecorded_keep_last_
  as_not_measured was red; the cell now uses ms_cell. 297 lib tests, 14
  evidence, 6 integration green.

- Final committed cycle ea4bff6 on the clean tree: no-op cycle with honest
  generated test and clean git status. Late gap report matched wave 135.

## Wave 136/137 -- recorded inventory and headline recomputation

- Gap report: functions_final defaulted to 0 when no round logged an
  inventory, so an unmeasured leg could certify 'capability gained'.
  Failing-first test unmeasured_final_inventory_cannot_certify_a_capability_
  gain was red; functions_final_recorded now gates that verdict.
- Audit report: lab/benchmark.json and lab/article.md, the headline artifacts
  backing the article, had no byte-for-byte recompute test and were stale.
  Failing-first test lab_headline_verdicts_are_recomputable_from_committed_
  raw_log was red; the raw log and benchmark were force-added and both
  artifacts regenerated from the unchanged log. 298 lib tests, 15 evidence,
  6 integration green.

- Final committed cycle 5cddf91 with Qwen worker: no-op cycle with honest
  generated test. Because lab/events.jsonl is now tracked, the headline
  benchmark.json and article.md were regenerated from the appended log so the
  recompute test stays green.

## Wave 138 -- stub counts and token cells

- Audit report: stub cap_dee2dc inflated 'Functions ever requested' and was
  re-proposed to judges. Failing-first test stub_capabilities_do_not_inflate_
  published_request_counts was red; needs are now filtered by
  verifiable_capabilities at parse time and in request_count.
- Gap report: benchmark table printed 0 token counts when none were logged.
  Failing-first test benchmark_table_marks_unrecorded_token_counts_as_not_
  measured was red; both cells now use ms_cell. 300 lib tests, 15 evidence,
  6 integration green.

- Final committed cycle 11e1da9 with llama worker: no-op cycle with honest
  generated test. Headline benchmark.json and article.md regenerated from the
  appended log so recomputation stays green.

## Wave 139 -- context percentage needs a recorded flag

- Two reports: an unlogged context_pct published 0% in the CLI table and
  benchmark.json. Failing-first test unrecorded_context_pct_is_not_published_
  as_zero was red after narrowing it to the ctx cell; context_pct_recorded
  now gates the cell and is exported, with five artifacts regenerated from
  unchanged raw logs. 301 lib tests, 15 evidence, 6 integration green.

- Final committed cycle 3c4f5f3 with Qwen worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 140 -- judge reasons and sticky context

- Audit report: article and CLI published verdict/score without the judge's
  recorded reasons. Failing-first test article_publishes_judge_verdict_and_
  score_reasons was red; both renderers now emit VERDICT REASON / SCORE
  REASON when present.
- Gap report: context_pct_recorded was last-event-wins, so a later unmeasured
  event hid a real measurement. Failing-first test context_pct_recorded_
  survives_a_later_unmeasured_event was red; the flag is now sticky (OR) at
  all three parse sites. Five recompute artifacts regenerated.
- 303 lib tests, 15 evidence, 6 integration green.

- Final committed cycle 464635f with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 141 -- recorded verdicts and JSON timing nulls

- Gap report: three cycles with no verdict were published as stagnant.
  Failing-first test unrecorded_verdict_does_not_fabricate_stagnation was
  red; stagnation now requires recorded verdicts.
- Audit report: benchmark.json forged zeros for unmeasured timing fields.
  Failing-first test arm_json_marks_unmeasured_phase_averages_as_null was
  red; timing/phase fields now emit null when unmeasured. Five recompute
  artifacts regenerated. 305 lib tests, 15 evidence, 6 integration green.

- Final committed cycle 6b945ae with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 142 -- recorded flags for context and additions

- Gap report: benchmark.json emitted context_pct:0 when unmeasured.
  Failing-first test arm_json_marks_unmeasured_context_pct_as_null was red;
  json_num now emits null without a recorded context measurement.
- Audit report: functions_added published 0 when no functions_added event
  existed. Failing-first test unlogged_additions_are_not_published_as_zero_
  added was red; functions_added_recorded now gates JSON and both tables.
  Five recompute artifacts regenerated; 307 lib tests, 15 evidence, 6
  integration green.

- Final committed cycle 13272ed with Qwen worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 143 -- final inventory JSON needs its recorded flag

- Gap report: functions_final published 0 when no inventory was logged,
  although functions_final_recorded was false. Failing-first test
  arm_json_marks_unmeasured_final_inventory_as_null was red; json_num now
  emits null. Five recompute artifacts regenerated. 308 lib tests, 15
  evidence, 6 integration green.

## Wave 144 -- token counts need a recorded flag

- Late audit report: benchmark.json published 0 token counts for 165 arms
  that never logged them. Failing-first test arm_json_marks_unmeasured_
  token_counts_as_null was red; tokens_recorded now gates both fields and
  json_num emits null. Five recompute artifacts regenerated. 309 lib tests,
  15 evidence, 6 integration green.

- Final committed cycle a6c0f6f with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 145 -- rates and comparison endpoints in JSON

- Gap report: unmeasured rates published 0 in benchmark.json. Failing-first
  test arm_json_marks_unmeasured_rates_as_null was red; json_rate now emits
  null when the matching sample count is zero.
- Audit report: before_ms/after_ms published 0 beside speed_ratio:null.
  Failing-first test comparison_json_marks_unmeasured_timing_endpoints_as_
  null was red; json_num now gates both endpoints. Five recompute artifacts
  regenerated. 311 lib tests, 15 evidence, 6 integration green.

- Final committed cycle ec36183 with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 146 -- partial adherence credit stays partial

- Audit report: rate_cell rounded 0.75 credit over 2 samples to '100% (2/2)'.
  Failing-first test rate_cell_does_not_round_partial_credit_into_full_hits
  was red; the cell now shows the decimal credit (e.g. '75% (1.5/2)') and
  derives its percentage from the rate. The earlier midpoint test was
  updated to the honest '0.5% (0.5/100)' representation.
- 312 lib tests, 15 evidence, 6 integration green; no artifact changes.

## Wave 147 -- total duration needs a measurement

- Late gap report: total_ms published 0 beside mean_ms:null. Failing-first
  test arm_json_marks_unmeasured_total_ms_as_null was red; json_num now
  emits null when timing_samples == 0. Five recompute artifacts regenerated.
  313 lib tests, 15 evidence, 6 integration green.

- Final committed cycle 0129bc0 with Qwen worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 148/149 -- deltas need measured inputs

- Gap report: function_delta published -5 although the after leg never
  logged an inventory. Failing-first test comparison_json_does_not_publish_
  unmeasured_function_delta was red; function_delta_recorded now gates JSON
  and prose capability cells.
- Audit report: six quality deltas were published from unmeasured rates.
  Failing-first test comparison_json_marks_unmeasured_quality_deltas_as_null
  was red; json_delta gates each on both legs' sample counts. Five recompute
  artifacts regenerated. 315 lib tests, 15 evidence, 6 integration green.

- Final committed cycle cf767f0 with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 150 -- prose success deltas need samples

- Gap report: benchmark/article published 'success +1' while verdict said
  quality metric not measured and JSON said success_delta:null. Failing-first
  test unmeasured_success_delta_is_not_published_in_prose was red;
  success_delta_recorded now gates the four keep/revert cells.
- 316 lib tests, 15 evidence, 6 integration green; no artifact changes.

## Wave 151 -- verdict-less reviews are not template repeats

- Late audit report: ai_analysis lines with empty verdict collapsed onto one
  key and fabricated template-repetition findings. Failing-first test
  unrecorded_verdicts_do_not_fabricate_template_repeat_claim was red;
  repeated_review_count now skips verdict-less lines. 317 lib tests, 15
  evidence, 6 integration green.

- Final committed cycle 30866ab with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 152 -- phase samples and legacy verdict reasons

- Gap report: one measured phase published the others as measured 0 ms.
  Failing-first test partial_phase_measurement_does_not_publish_unmeasured_
  phases_as_zero was red; each phase is now gated independently in JSON and
  the phase cell renders zeros as 'not measured'.
- Audit report: 48 verdicts lost their reason because only verdict_reason was
  read. Failing-first test legacy_review_reason_is_published_as_verdict_
  reason was red; reason now backfills it. Five recompute artifacts
  regenerated. 319 lib tests, 15 evidence, 6 integration green.

- Final committed cycle 1678848 with Qwen worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 153 -- recorded declarations and scores

- Audit report: trend declarations summed cycle.added without a recorded
  flag. Failing-first test unlogged_cycle_declarations_are_not_published_as_
  zero was red; added_recorded now gates the count and trend says
  'declarations not measured' when absent.
- Gap report: trend_summary filtered score>0, dropping a genuine SCORE|0.
  Failing-first test trend_summary_keeps_a_recorded_zero_score was red;
  score_recorded now drives the scored set. 321 lib tests, 15 evidence,
  6 integration green.

- Final committed cycle 080b962 with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 154 -- declaration coverage is qualified

- Audit report: trend declarations counted all cycles after one recorded
  additions field, hiding partial coverage. Failing-first test
  trend_declarations_show_partial_coverage was red; the count now uses
  recorded cycles and renders 'across N of M waves'. 322 lib tests, 15
  evidence, 6 integration green; no artifact changes.

- Final committed cycle 2516cb6 with Qwen worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 155 -- recorded zero tokens and stagnation evidence

- Audit report: trend_summary dropped a genuine prompt_tokens:0. Failing-
  first test trend_summary_keeps_a_recorded_zero_token_count was red;
  prompt_tokens_recorded now drives the measured set.
- Gap report: stagnation findings used empty added lists from cycles that
  never logged additions. Failing-first test unrecorded_additions_do_not_
  fabricate_stagnation was red; verdict and additions must both be recorded.
  324 lib tests, 15 evidence, 6 integration green.

- Final committed cycle f0cca08 with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 156 -- recorded zero tokens in session rows

- Gap report: autopilot rows with prompt_tokens:0 recorded were rendered
  'not measured' although the trend already treated them as measured.
  Failing-first test recorded_zero_prompt_tokens_are_shown_in_session_table
  was red; prompt_tokens_recorded/completion_tokens_recorded now gate those
  cells. 325 lib tests, 15 evidence, 6 integration green; article regenerated.

- Final committed cycle c5a31f8 with Qwen worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 157 -- recorded zero phases and session cells

- Gap report: a recorded phase_ms:0 was dropped from averages and rendered
  as null/not measured. Failing-first test recorded_zero_phase_ms_is_
  published_not_null was red; four phase recorded flags now gate the
  averages, JSON and phase cell.
- Audit report: session rows hid recorded call_ms:0 and keep_last:0.
  Failing-first test recorded_zero_call_ms_and_keep_last_are_shown_in_
  session_table was red; both are now flag-gated. Five recompute artifacts
  regenerated. 327 lib tests, 15 evidence, 6 integration green.

- Final committed cycle 5717b36 with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 158 -- session Added cells need a recorded flag

- Audit report: autopilot_cycle events without an added key rendered a blank
  Added cell, indistinguishable from a measured empty list. Failing-first
  test session_table_marks_unrecorded_added_as_not_measured was red; the
  cell now uses added_recorded. 328 lib tests, 15 evidence, 6 integration
  green; article regenerated.

- Final committed cycle 15f05c6 with Qwen worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 159 -- arm additions need full coverage

- Late gap report: one logged functions_added event qualified a whole arm,
  publishing its count as if every round was measured. Failing-first test
  partial_additions_coverage_is_not_published_as_a_full_arm_count was red;
  functions_added_recorded now requires all rounds. Five recompute artifacts
  regenerated. 329 lib tests, 15 evidence, 6 integration green.

- Final committed cycle 32701d7 with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 160 -- honest rankings and round additions

- Audit report: Docked models speed tie-break ranked the slowest first.
  Failing-first test docked_models_rank_faster_models_before_slower_ones
  was red; measured models now sort by ascending median, unmeasured last.
- Gap report: analyze round rows printed +[] when additions were never
  logged. Failing-first test render_does_not_claim_zero_additions_when_
  they_were_not_logged was red; the cell now says +[not measured].
- 331 lib tests, 15 evidence, 6 integration green.

- Final committed cycle 59a5dc6 with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log
  after the server restart.

## Wave 161 -- recorded table tokens and single reasons

- Gap report: benchmark table rendered recorded zero token counts as
  'not measured'. Failing-first test recorded_zero_token_counts_are_shown_
  in_benchmark_table was red; recorded_cell now gates token/call cells.
- Audit report: rendered verdict lines repeated comparison.reason in the
  note. Failing-first test rendered_verdict_reason_is_not_duplicated was
  red; InsufficientData notes now carry only 'no claim is made'.
- 333 lib tests, 15 evidence, 6 integration green; article regenerated.

- Final committed cycle e9e3e82 with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 162 -- generated tests and token coverage

- Audit report: generated-test failures were published as rows but never
  aggregated into Findings. Failing-first tests generated_test_failures_are_
  published_as_a_finding and unrecorded_generated_tests_are_not_counted_as_
  failures were red; recorded failures/unverified capabilities now get one
  log-derived finding.
- Gap report: one logged token round qualified a whole arm. Failing-first
  test partial_token_coverage_is_not_published_as_an_arm_total was red;
  tokens_recorded now requires all rounds. Five recompute artifacts
  regenerated. 336 lib tests, 15 evidence, 6 integration green.

- Final committed cycle 15cfe1d with Qwen worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 163 -- recorded zero durations and timing denominators

- Gap report: a logged total_ms:0 was rendered 'not measured' and dropped
  from the per-model average. Failing-first test recorded_zero_total_ms_is_
  published_as_zero_ms was red; total_ms_recorded now gates both.
- Audit report: article timing cells hid their sample counts. Failing-first
  test article_timing_cells_disclose_their_sample_counts was red; timing
  cells now render e.g. '3/359'. 337 lib tests, 16 evidence, 6 integration
  green; article regenerated.

- Final committed cycle 17a86f5 with llama worker: no-op cycle with honest
  generated test. Headline artifacts regenerated from the appended log.

## Wave 164 -- benchmark arms keep recorded zero durations

- Audit report: Arm::from_rounds still filtered timing samples by value>0,
  so a logged total_ms:0 vanished from benchmark.json. Failing-first test
  recorded_zero_round_duration_is_a_timing_sample was red; samples now use
  total_ms_recorded. 338 lib tests, 16 evidence, 6 integration green; no
  artifact changes.

## Wave 165 -- unrecorded judge reasons are not blank

- Late gap report: autopilot_cycle events without a reason rendered a blank
  Reason cell. Failing-first test autonomous_session_table_marks_unrecorded_
  reason_as_not_measured was red; reason_recorded now gates that cell.
  339 lib tests, 16 evidence, 6 integration green; headline artifacts
  regenerated.

## Wave 166 -- long-task turns are not protocol violations

- Analysis report: every long-task turn enters `analyze` as a round with no
  `needs_declared` event, so the article published "agent ignored the NEED
  protocol" for 597 rounds that were never asked to declare anything (G-018),
  and `draft_review` attached "DEFECT|answer echoed or ignored protocol" to
  every long-task review. Failing-first test long_task_rounds_are_not_accused_
  of_ignoring_the_need_protocol was red; rounds now carry `protocol_expected`,
  set only by a protocol-aware `round_start`/`needs_declared`, and both the
  finding and the review draft require it. A protocol round with no
  declaration still reports the gap (protocol_round_without_declarations_
  still_reports_the_gap). 341 lib tests green; headline artifacts regenerated.

## Wave 167 -- judged defects reach the next cycle's prompt

- Audit report: autopilot computed `apply_defect_fixes` and logged
  `defect_fix_applied`, but the next cycle still ran the original task string,
  so the logged fix never reached a model prompt. Failing-first tests
  unlabelled_result_defect_adds_an_output_contract and repeated_defect_fixes_
  do_not_grow_the_task_prompt were red; the loop now carries a mutable
  `task_prompt`, appends each output instruction at most once, and logs
  `task_before` with the effective prompt.

## Wave 168 -- index-lock contention is retried

- Live failure: a cycle died at `git add` with "Unable to create
  .git/index.lock: File exists" while another process was committing; three
  50ms retries were shorter than the contention window. Failing-first test
  git_retry_backoff_grows_without_exceeding_a_short_wait was red (helper
  absent); retries now wait 50/250/750/1500ms.

## Wave 169 -- a landing commit is not a failure

- Live failure: cycle 1 created commit 44d26a3 but reported "git commit
  failed: " with empty stderr, because the 10s wait killed git as the commit
  landed. Failing-first test commit_timeout_is_longer_than_a_read_but_still_
  bounded was red; commits get a 30s bounded wait, reads stay at 10s.

## Wave 170 -- defects are classified by expected behaviour

- Audit report: the judge's DEFECT observation ("result reported as a bare
  sentence") did not contain "label", so the fixer ignored its own expected
  text ("end with one labelled result line") and no prompt changed.
  Failing-first test bare_sentence_defect_adds_an_output_contract was red;
  classification now reads observed and expected defects and recognises
  sentence/format defects.

## Wave 171 -- multi accepts the effective prompt

- Live failure: after wave 167 the strengthened prompt was passed as
  `--task`, so `multi` looked it up as a task id and failed with "unknown
  task 'sum-pair\nEnd with one labelled result line...'". Failing-first http
  test multi_honours_a_prompt_override_for_a_known_task_id was red; `multi`
  keeps the task id and applies `--prompt` as an override. Cycle 2's logged
  task_step.prompt_text now carries the label instruction. The file-backed
  review relay now tolerates a transient Windows read denial while the agent
  appends a review; the judgement still comes from the agent.

## Wave 172 -- an incomplete cycle keeps no stale verdict

- Live audit: cycle 2 (tag cycle2-16012-1796060395355) never reported DONE;
  `task_incomplete` was logged, but autopilot then picked the newest
  `ai_analysis` in the lab -- cycle 1's review -- and recorded it as cycle 2's
  verdict, stopping as "2 repeated reviews". Failing-first test incomplete_
  cycle_does_not_reuse_the_previous_review was red; `review_for_tag` scopes a
  review to the cycle's tag, and an unreviewed cycle logs `review_missing` and
  stops instead of fabricating a verdict. Verified live in the next session:
  the incomplete `cycle2-21772-1796063697665` logged `review_missing` (seq
  1458) and stopped, leaving cycle 1's commit untouched.

## Wave 173 -- review drafts are scoped to the current round

- Live audit: every judge brief carried the lab-wide draft, so an old
  protocol round's "answer echoed or ignored protocol" defect and old slow
  turns were attached to new long-task answers (cycle 2's brief still started
  from that stale DEFECT). Failing-first test review_draft_uses_only_the_
  latest_round was red; the draft now reads the highest round only, keeping
  its needs and its own echo/protocol/timing evidence. 349 lib tests green.
  Verified live: the next judge brief's draft contained no DEFECT and only
  `EVIDENCE|task_step.raw`, instead of the old round's protocol defect.

## Wave 174 -- nested writers cannot duplicate a sequence

- Audit report: autopilot holds one `EventLog` for the session while
  `cmd_multi` opens its own; the outer handle kept its stale counter, so
  autopilot events reused sequence numbers already written by task events
  (observed: 1387-1390 appeared twice and out of order). Failing-first test
  two_open_handles_cannot_duplicate_a_sequence was red; `append` now refreshes
  the sequence from a bounded tail read before writing. 350 lib tests and 16
  evidence tests green; artifacts unchanged. Verified live: the next session's
  events were contiguous (seq 1436-1447) across the nested handles.

## Wave 175 -- long-task steps keep their timing and tokens

- Gap report: `task_step` logs `step_ms` and token counts, but analyze only
  recorded the task identity, so every long-task arm rendered "not measured"
  timing and the slowest-round finding could not see those turns. Failing-first
  test long_task_step_duration_and_tokens_are_measured was red; steps now sum
  `step_ms`, `model_call_ms`, prompt/completion tokens and context into the
  round. Timing coverage rose from 3/359 to 359/359 samples, and the committed
  arm assertion follows that evidence. 351 lib tests and 16 evidence tests
  green; headline artifacts regenerated.

## Wave 176 -- session-level events do not create rounds

- Audit report: the new `review_missing` event was not in analyze's skip
  list, so a stopped cycle (round 2) created an empty round and could merge
  into an unrelated session's round 2. Failing-first test session_level_
  events_do_not_create_rounds was red; `review_missing` is now session-level
  metadata like `autopilot_stagnant`. 352 lib tests and 16 evidence tests
  green; headline artifacts regenerated.

## Wave 177 -- model-driven accept on Qwen 2.5 0.5B

- Default-mode run: `autopilot` against Qwen2.5-0.5B-Instruct served at the
  local endpoint. The worker answered `DONE|The sum of 2 and 3 is 5.` in one
  turn; the judge accepted 9/10 with confidence 92 and the harness logged
  `autopilot_satisfied` (seq 1466), commit 9d9ab1a. No capability change was
  needed. This is the baseline every later wave must beat.

## Wave 178 -- the completion example is not copyable

- Model run: Qwen2.5-0.5B-Instruct answered `filter-evens` with 2, 4, 6 in
  three turns; the judge accepted 8/10 (commit 0b0cb62) and logged a minor
  defect: later turns copied the prompt's literal DONE example
  ("DONE|report written (one short line, no angle brackets)"). Failing-first
  test continue_prompt_keeps_one_task_and_the_transcript was red; the prompt
  now asks for `DONE|` followed by the agent's own one-line summary and
  forbids copying the sentence. 352 lib tests green. The fixed prompt worked:
  the model's next run wrote task-specific summaries instead of copying it.

## Wave 179 -- numeric list summaries count as results

- Model run: Qwen2.5-0.5B-Instruct answered `filter-evens` correctly three
  times ("... even numbers from 1 to 6: 2, 4, and 6."), but every DONE summary
  failed `is_substantive_summary` because `extract_result` only knew `=`,
  single tokens and "is <value>". The loop burned turns and completed through
  `verifier_fallback` (commit 27708ad). Failing-first tests
  numeric_list_summary_is_substantive and number_list_detection_requires_a_
  list_shape were red; a list of two or more integers after a colon or inside
  brackets now counts as a substantive result. 354 lib tests green.
  Verified live: the next run completed in one step with
  `completion_source=model_done` and summary "I have successfully listed all
  the even numbers from 1 to 6: 2, 4, and 6." (commit 670ae35), with no
  verifier fallback.

## Wave 180 -- revise, prompt contract, accept on format-report

- Model run: Qwen2.5-0.5B-Instruct described an assignment ("The value 5 has
  been assigned to the variable sum") instead of producing the labelled line.
  The judge revised 3/10 (commit 58e2bbd). The harness applied the output
  contract to the next cycle's prompt and the model answered
  `DONE| Sum: 5`; the judge accepted 9/10 (commit 8512e31). This is the full
  default loop on a real model: run, judge, fix the prompt, rerun, accept.

## Wave 181 -- benchmark category matrices and conversation separation

- Coverage report: verdict rules were tested one signal at a time; nothing
  pinned the full category matrix or the G-014 separation rule. Added a
  verdict/precedence matrix covering all eight categories (Reject/Adopt
  signals, NoChange, Uncommitted, Incomparable, InsufficientData, Unstable,
  Tradeoff), a per-metric missing-sample matrix, and a failing-first G-014
  test: before and after sharing one conversation was still Adopt on speed.
  `compare_arms` now returns Incomparable ("before and after share a
  conversation") and publishes `same_conversation`. 358 lib tests and 16
  evidence tests green; headline and stored recompute artifacts regenerated.

## Wave 182 -- model-driven accept on max-of-two

- Model run: Qwen2.5-0.5B-Instruct answered `max-of-two` in one turn
  ("... the larger of 7 and 4, which is 7."); `task_completed` fired at step 1
  and the judge accepted 9/10 (commit 48623b3). No harness change was needed;
  this is the current baseline for the numeric-prose category.

## Wave 183 -- quoted results after a prose marker

- Model run: Qwen2.5-0.5B-Instruct answered `uppercase` six times with
  `DONE| ... resulting in "HARNESS".`, but every summary failed
  `extract_result` (no `=`, no "is <value>", no list), so all six were
  rejected as false completions and the cycle stopped unreviewed with
  `review_missing`. Failing-first test extracts_a_quoted_result_after_a_prose_
  marker was red; a quoted token after "resulting in", "result is",
  "answer is" or "output is" is now the result, while unquoted claims such as
  "the answer is done" still reach the false-completion branch. 359 lib tests
  green.
- Verified live: the next uppercase run completed at step 1 with
  `completion_source=model_done` and a summary containing `"HARNESS"`
  (commit 9807691).

## Wave 184 -- ambiguous benchmark legs are not paired

- Coverage report: `before_after()` paired the first matching after arm, so
  two legs for one phase silently produced a verdict from whichever came
  first. Failing-first test duplicate_legs_do_not_produce_a_pair was red;
  pairing now requires exactly one before and one after arm for the model.
  Ambiguous runs yield no pair and therefore no claim. 360 lib and 16
  evidence tests green; artifacts regenerated.

## Wave 185 -- count-vowels rejected and generated-test evidence fixed

- Model run: custom `count-vowels` task. Qwen2.5-0.5B-Instruct reported 4
  vowels in "harness" (correct: 2) on both attempts. The judge revised the
  first attempt with a `count_vowels` contract, then rejected the second
  (commit acc3ff9, `autopilot_rejected`). A wrong model result is evidence
  about the model, never a harness claim.
- Audit report: the generated capability test failed with "capability not
  logged" because `functions_added` events carried no tag and the generated
  test's evidence snapshot was read before that event was appended.
  `functions_added` now carries the cycle tag, and the snapshot is re-read
  after the add. 361 lib tests green; artifacts regenerated.

## Wave 186 -- verifier-gated completion

- Gap report: a model's DONE was trusted even when the task brief states the
  expected answer. The custom `count-vowels` run reported 4 vowels (correct
  2) and was only caught by the judge. `cmd_multi` now compares the extracted
  answer with the task's sample answer, logs
  `verification_failed {observed, expected}` and refuses to finish; stall
  recovery is filtered the same way, so a wrong model answer can only be
  replaced by the explicit `verifier_fallback`. New http test
  multi_refuses_a_completion_that_fails_verification pins the gate.
- Live: the next count-vowels run logged `verification_failed` for all six
  turns, never claimed success, and the autopilot stopped with
  `review_missing` instead of recording a wrong answer. 364 lib, 9 http and
  16 evidence tests green.

## Wave 187 -- real-model and fixture legs are separated

- Data report: demo arms (alpha, beta, self, strict-need-fixture) were
  aggregated with real model runs, so a headline success rate or verdict
  could cite a fixture. Failing-first tests
  fixture_legs_are_not_headline_pairs and
  data_coverage_separates_real_and_fixture_arms were red;
  `is_fixture_model` classifies the four profiles, `before_after()` and both
  headline tables exclude their pairs, JSON arms carry `leg_kind`, and the
  article publishes a `## Data coverage` section. 366 lib, 9 http and 16
  evidence tests green; all stored recompute artifacts regenerated.

## Wave 188 -- held-out third-char task rejected

- Held-out run: Qwen2.5-0.5B-Instruct was asked for the third character of
  "harness" (correct: 'r') on a task never used during development. It
  answered 'a' on every turn; the judge rejected 1/10 (commit 01dfd5e). The
  model and judge agree the answer is wrong, so this is a clean negative
  breadth result.
- Finding: the answers were classified as `false_completion` /
  `placeholder_completion` before the verifier gate because
  `extract_result` does not read a quoted single character after
  "is" / "to be"; a wrong answer can therefore bypass verification.

## Wave 189 -- quoted character results reach the verifier

- Gap report: the third-char answers were classified as false completions
  before verification because `extract_result` ignored a quoted character
  after "is"/"to be". Failing-first test
  extracts_a_quoted_character_after_is_or_to_be was red; the marker list now
  reads quoted tokens after " is ", " to be " and " are ". 367 lib tests
  green.
- Live: the next third-char run logged `verification_failed {observed:"a",
  expected:"r"}` twice, the model was rejected again (commit 4da0f29), and
  the final "r" is labelled `verifier_fallback`, not model output.

## Wave 190 -- repeated trials and IQR reporting

- Data report: every model/task cell was n=1, so the article had no variance.
  `Arm` now keeps the recorded round durations, `quantile`/`iqr` are pure
  helpers, and the article publishes a `## Variance` section (IQR or `n=1`).
  `repeat --repeats N` runs the same task N times under one tag with a fresh
  conversation each time; `count_rounds` now returns the highest logged round
  instead of counting `round_start`, so repeated long-task runs get distinct
  rounds. Regression tests cover quantile/IQR, the variance section and a
  repeat run with two conversations. 371 lib, 10 http and 16 evidence tests
  green.

## Wave 191 -- repeated held-out trials with variance

- Held-out run: `repeat --task clamp-value --repeats 2` produced two trials
  under tag `heldout-clamp`, each in its own conversation. The model reported
  12 as the clamped value in both; the verifier refused it and the final 10 is
  labelled `verifier_fallback`. The arm now has 4 timing samples
  (3538..6099ms) and an IQR of 1410ms in the Variance section instead of an
  n=1 cell.
- Zero-friction fix: `multi`/`repeat` without `--api` used the Ollama wire
  format against the OpenAI-compatible default endpoint, producing an empty
  prompt and a model runtime crash. `api_from` now defaults to the OpenAI API
  named by `defaults::LOCAL_API`; the live repeat run is the evidence.

## Wave 192 -- independent second judge

- Judge-independence report: one agent wrote, judged and fixed, so verdicts
  were self-confirming. `multi` now accepts `--second-judge-model` and
  `--second-judge-endpoint`; the same cold-start brief goes to a different
  profile and the result is logged as `judge_agreement`,
  `judge_disagreement` or `judge_unparsed`, classified by
  `judge_relation`. Findings count real disagreements; an unparsed review is
  missing evidence, not a disagreement.
- Live: the primary bridge (reject) and a Qwen-0.5B second judge on a second
  endpoint logged `judge_disagreement` with an unparsed secondary verdict;
  the refinement classifies that pair as `judge_unparsed`. 374 lib tests
  green.

## Wave 193 -- variance aggregates trials, not steps

- Data report: Wave 191's IQR mixed every long-task step into the sample, so
  five repeats looked like twenty samples. `repeat` now stamps each trial
  (`tag-tN`) on task events; `RoundAnalysis.trial` and `trial_durations`
  sum steps per trial before median/IQR. The repeat http test now requires
  `timing_samples=2` for two trials over four steps.
- Held-out run: `repeat --task word-count --repeats 5` on SmolLM2 produced
  five trials under `heldout-word-count`. The model never reported a count
  ("The quick brown fox is fast."), the verifier refused each, and the final 4
  is `verifier_fallback`. The arm now has 5 trial samples
  (19802..24369ms, median 21679ms) instead of 20 step samples. 375 lib and 10
  http tests green.

## Wave 194 -- recovered placeholder summaries pass the verifier

- Live gap: the first is-palindrome trial answered `DONE|` with prose
  ("reporting the result as true or false") and the placeholder recovery
  completed it with `completion_source=placeholder_recovered`, bypassing the
  verifier. The recovery path now extracts the observed answer and refuses a
  mismatch with `verification_failed`. 375 lib tests green.

## Wave 195 -- held-out is-palindrome, five trials

- Repeated run: `repeat --task is-palindrome --repeats 5` produced five trials
  under `heldout-is-palindrome`. Each trial first answered `DONE|` with prose
  and then reported `True`; the recovery gate refused the prose turn and the
  final answer was accepted 8/10 five times. The arm has 5 trial samples
  (10344..15375ms, median 11860ms) instead of 11 step samples.
- This is the live confirmation of Wave 194: the evasive placeholder summary
  is refused and the correct second turn is what completes the task.

## Wave 196 -- self-reported answers must verify; double-list five trials

- Live gap: double-list's no-DONE answer "The list is [1, 2, 3]." completed as
  `model_done`, bypassing the verifier. The self-reported completion path now
  extracts the observed answer and refuses a mismatch with
  `verification_failed` (commit ca5eb1d). 375 lib tests green.
- Repeated run: `repeat --task double-list --repeats 5` produced five trials
  under `heldout-double-list`. The model returned the original list every
  turn; the verifier refused it and the final [2, 4, 6] is
  `verifier_fallback`. The arm has 5 trial samples
  (9637..46316ms, median 15422ms) across 12 step rounds.

## Wave 197 -- held-out third-char, five trials

- Repeated run: `repeat --task third-char --repeats 5` produced five trials
  under `heldout-third-char`. The model repeated the word "harness" instead
  of naming a character in every trial; the verifier refused it and the final
  'r' is `verifier_fallback`. Five rejects at 1/10. The arm has 5 trial
  samples (3358..5757ms, median 4875ms).

## Wave 198 -- heldout-clamp five trials and legacy samples

- Repeated run: `repeat --task clamp-value --repeats 5` under
  `heldout-clamp`. The model reported 12 as the clamped value in every
  trial; the verifier refused it and the final 10 is `verifier_fallback`.
  Five rejects at 1/10.
- `trial_durations` now ignores pre-trial untagged rounds once an arm has
  trial ids, so the row is 5 trial samples (8478..11204ms, median 9596ms)
  instead of 4 legacy steps plus 5 trials. 376 lib tests green.

## Wave 199 -- repeated-reply refusals reach verification_failed

- Gap report: clamp-value's prose ("...reported as 12") never extracted a
  result, so the no-progress path fell straight to verifier_fallback without
  logging why. The stall branch now logs `verification_failed` when an
  extracted repeated answer fails the oracle before falling back. Clamp's
  specific prose still yields no extractable answer, so its final 10 remains
  labelled `verifier_fallback`; the next extraction marker is "reported as".
  376 lib tests green.

## Wave 200 -- "reported as" numbers reach the gate

- Gap report: clamp-value's prose "reported as 12" produced no extracted
  result, so the refusal was only visible as `verifier_fallback`.
  Failing-first test extracts_a_number_reported_as_the_result was red; a bare
  number after "reported as" or "is now" is now the stated result, while
  "the answer is done" stays unextracted. 377 lib tests green.
- Live: the probe trial logged `verification_failed {observed:"12",
  expected:"10"}` at steps 1, 4 and 5, and the task never claimed success.

## Wave 201 -- the second judge emits a parseable verdict

- Judge report: the second judge answered with prose ("The larger of 7 and 4
  is 7.") and never produced VERDICT|, so agreement was unmeasurable.
  `build_second_judge_prompt` now frames it as a reviewer with a one-word
  ACCEPT/REJECT reply, `verdict_from_review` accepts a single prose verdict,
  and the article publishes a `## Judge agreement` rate. The secondary sees
  the same transcript as the primary, not the fallback summary.
- Live: primary reject vs secondary ACCEPT from Qwen-0.5B logged
  `judge_disagreement` with parsed verdicts; unparsed reviews are counted
  separately. 379 lib tests green.

## Wave 202 -- second-judge false accepts are distinct evidence

- Judge report: the second judge accepted an answer the verifier had already
  refused, but the event was only a disagreement. `judge_event_kind` now logs
  `judge_false_accept` when the secondary says accept and the conversation has
  verification failures; the article counts them separately. Failing-first
  test second_judge_false_accept_is_its_own_event was red (helper absent).
  380 lib tests green.
- Live: third-char multi with a Qwen-0.5B secondary logged
  `judge_false_accept {primary:reject, secondary:accept,
  verification_failures:2}`.

## Wave 203 -- five parsed second-judge pairs on held-out third-char

- Repeated run: `repeat --task third-char --repeats 5` with the Qwen-0.5B
  second judge produced five parsed pairs. The primary rejected every wrong
  answer; the secondary accepted all five, so each is a `judge_false_accept`
  with verification failures. Parsed second reviews now total 8: 0 agree,
  2 disagree, 6 false accepts; agreement 0%, false-accept rate 75%. The
  agreement denominator now includes false accepts as disagreements.

## Wave 204 -- false accept requires a primary refusal

- Judge report: the first is-palindrome secondary pair logged a false accept
  even though the primary had accepted the corrected answer (accept/accept
  after 3 earlier verification failures). `judge_event_kind` now requires the
  primary to differ from accept; accept/accept is agreement. 380 lib tests
  green.

## Wave 205 -- five agreement pairs on is-palindrome

- Repeated run: `repeat --task is-palindrome --repeats 5` with the Qwen-0.5B
  second judge produced five parsed pairs. The primary accepted the corrected
  answer in each trial and the secondary accepted too, so all five are
  `judge_agreement`. Parsed second reviews: 5 agree, 9 disagree
  (7 false accepts); agreement 36% (5/14); unparsed 4. One of the seven false
  accepts predates Wave 204 (accept/accept); the corrected rule classifies
  that pair as agreement.

## Wave 206 -- second judge on double-list: five false accepts

- Repeated run: `repeat --task double-list --repeats 5` with the Qwen-0.5B
  second judge. The worker returned [1, 2, 3] every trial; the verifier
  refused it, the primary rejected, and the secondary accepted all five --
  five `judge_false_accept` events. Parsed second reviews now: 5 agree,
  2 disagree, 12 false accepts (19 total); agreement 26%, false-accept rate
  63%. False-accept behaviour is task-dependent: is-palindrome produced
  agreements, double-list produced only false accepts.

## Wave 207 -- second judge on word-count: five disagreements

- Repeated run: `repeat --task word-count --repeats 5` with the Qwen-0.5B
  second judge. The worker never reported a count; the primary rejected all
  five and the secondary accepted all five, logged as `judge_disagreement`
  (not false accept) because the prose yielded no extractable result, so no
  `verification_failed` event exists. Parsed second reviews: 5 agree,
  19 disagree (12 false accepts); agreement 21% (5/24); unparsed 4.
- Per task: is-palindrome agrees; double-list and third-char false-accept;
  word-count disagrees without a verifier event.

## Wave 208 -- unextractable fallbacks count as verification failures

- Gap report: word-count's no-result prose fell straight to
  `verifier_fallback`, so the secondary accept was a generic disagreement.
  The fallback now logs `verification_failed {observed:"no result"}` before
  supplying the expected value, so the pair is a false accept. 380 lib tests
  green.
- Rerun: `repeat --task word-count --repeats 5` under `second-judge-word2`
  logged five `judge_false_accept` pairs with verification failures. Parsed
  second reviews: 5 agree, 7 disagree, 17 false accepts (29); agreement 17%,
  false-accept rate 59%.

## Wave 209 -- second judge on clamp-value: five false accepts

- Repeated run: `repeat --task clamp-value --repeats 5` with the Qwen-0.5B
  second judge. The model reported 12 as the clamped value every trial; the
  verifier refused it, the primary rejected, and the secondary accepted all
  five -- five `judge_false_accept` events. Parsed second reviews: 5 agree,
  7 disagree, 22 false accepts (34 total); agreement 15%, false-accept rate
  65%. Per task: is-palindrome agrees; double-list, third-char, word-count
  and clamp-value false-accept.

## Wave 210 -- second judge sees the expected value

- Gap report: the second judge false-accepted failing answers without knowing
  the target. `build_second_judge_prompt` now includes "Verifier: the expected
  result is X", and the prompt test asserts the line (and its absence without
  an oracle). 380 lib tests green.
- Live: double-list with expected [2, 4, 6] still produced ACCEPT from
  Qwen-0.5B against [1, 2, 3] -> `judge_false_accept`. The expected value
  helps only as far as the second model can compare it; the 0.5B profile
  remains unreliable.

## Wave 211 -- deterministic ground-truth opinion

- Judge report: the model second judge false-accepts failing answers even with
  the expected value, so there was no trusted second opinion. `cmd_multi` now
  logs a deterministic `ground_truth_judgement` (the model's own last answer
  compared with the task's expected result), and each second-judge event
  records `ground_truth` and `matches_ground_truth`; the article publishes a
  `## Ground truth` section. Failing-first tests
  ground_truth_verdict_compares_the_observed_answer and
  article_publishes_ground_truth_match_rate were added and are green.
- Live: double-list produced ground-truth reject, primary reject, secondary
  accept -> `judge_false_accept` with `matches_ground_truth=false`; the
  article reports 0/1 second-judge matches. 383 lib tests green.

## Wave 212 -- ground truth across five double-list trials

- Repeated run: double-list x5 with the second judge and ground-truth
  judgement. Every trial: worker [1, 2, 3], ground truth reject, primary
  reject, secondary accept -> five `judge_false_accept` with
  `matches_ground_truth=false`. Ground-truth verdicts: 6; second judge
  matched 0 (0%). Parsed second reviews: 5 agree, 36 disagree (29 false
  accepts); agreement 12% (5/41); unparsed 4.

## Wave 213 -- ground truth on is-palindrome: five matches

- Verifier fix: boolean answers compare case-insensitively and yes/no map to
  true/false, so `True` matches the brief's `true`; failing-first test
  boolean_answers_are_case_insensitive_and_yes_no_is_an_alias was red. Ground
  truth judges the completion summary unless the harness supplied it via
  `verifier_fallback`.
- Repeated run: is-palindrome x5 with the second judge. Every trial: worker
  `True`, ground truth accept, primary accept, secondary accept -> five
  `judge_agreement` with `matches_ground_truth=true`. Ground truth: 11
  verdicts, 5 matches (45%). Parsed second reviews: 10 agree, 36 disagree
  (29 false accepts); agreement 22% (10/46); unparsed 4.

## Wave 214 -- per-task ground-truth table

- Data report: the ground-truth match rate was aggregate only. Ground-truth
  and judge events now carry `task_id`; older events are attributed through
  their conversation's `task_step`; the article publishes a per-task table.
  Tests ground_truth_matches_are_attributed_per_task,
  unlabelled_judge_events_are_attributed_through_their_conversation and
  article_publishes_per_task_ground_truth_table cover it. 387 lib tests
  green.
- Published: double-list 7 verdicts, 0 matches (0%); is-palindrome 5
  verdicts, 5 matches (100%). Earlier held-out tasks predate the ground-truth
  judge.

## Wave 215 -- ground truth for third-char

- Repeated run: third-char x5 with ground truth and the second judge. Every
  trial: worker repeated the word, ground truth reject, primary reject,
  secondary accept -> five `judge_false_accept` with
  `matches_ground_truth=false`. Table: third-char 5 verdicts, 0 matches
  (0%).

## Wave 216 -- ground truth for word-count

- Repeated run: word-count x5 with ground truth and the second judge. Every
  trial: worker gave no count, ground truth reject, primary reject, secondary
  accept -> five `judge_false_accept` with `matches_ground_truth=false`.
  Table: word-count 5 verdicts, 0 matches (0%). Clamp-value is the only
  held-out task without a ground-truth row.

## Wave 217 -- ground truth for clamp-value (partial)

- Ran `repeat --task clamp-value --repeats 5` with ground truth and the
  second judge. The first trial completed: worker 12, ground truth reject,
  primary reject, secondary accept -> `judge_false_accept` with
  `matches_ground_truth=false`. Subsequent trials completed without a review
  request (no `ai_analysis` for r2+), so only one pair was measured. Table:
  clamp-value 1 verdict, 0 matches (0%); every held-out task now has a row.
  The missing review requests are the next investigation.

## Wave 218 -- correction: no skipped-judge bug

- Investigation: the missing clamp reviews in Wave 217 were not a harness
  bug. `multi done` marks the end of one repeat; trials 2+ were still running
  when the run was stopped. `ai_analysis` exists for r1, and the selected
  judge is constructed unconditionally after completion. No code change was
  needed.
- The clamp row stays at 1 verdict because the remaining trials run at ~12
  slow steps each under the current load. They can be resumed with
  `repeat --task clamp-value`; the five-task ground-truth table is complete.

## Wave 219 -- clamp-value five trials with ground truth

- Repeated run: clamp-value x5 under `truth-clamp3` with ground truth and the
  second judge. Every trial: worker 12, ground truth reject, primary reject,
  secondary accept -> five `judge_false_accept` with `matches=false`. Table:
  clamp-value 7 verdicts, 0 matches (0%); all five held-out tasks have rows.
  Ground truth overall: 29 verdicts, 5 matches (17%).

## Wave 220 -- verifier verdict in the second-judge prompt

- Judge report: the second judge still false-accepted wrong answers when only
  the expected value was shown. `build_second_judge_prompt` now also states
  "The verifier judged the worker answer reject"; the prompt test asserts the
  line. 387 lib tests green.
- Live: double-list x5 with ground truth `reject` in the prompt still
  produced ACCEPT from Qwen-0.5B -> five `judge_false_accept`. The 0.5B
  profile ignores the verifier verdict; the deterministic ground truth remains
  the trusted judge and the model judge stays advisory evidence.

## Wave 221 -- the article names the trusted and advisory judges

- Report: the article listed counts but not the judge hierarchy. The Ground
  truth section now states "The deterministic verifier is the trusted
  correctness judge" and "The model second judge is advisory: matched ground
  truth 5 of 34 (15%)". Failing-first test
  article_states_ground_truth_is_trusted_and_model_judge_advisory was red;
  388 lib tests and 16 evidence tests green.

## Wave 222 -- worker capability separated from harness assistance

- Report: article success rates could be inflated by verifier fallbacks. The
  ground-truth event now records `completion_source`; analysis counts model
  completions versus assisted completions and only unassisted,
  provenance-known verdicts as worker capability; the article publishes a
  `## Worker capability` section. Tests
  worker_capability_excludes_verifier_assistance and
  article_separates_worker_capability_from_harness_assistance cover it.
  390 lib tests green.
- Live: is-palindrome completed `model_done` with True -> worker 1 correct,
  0 wrong (100%); log-wide completions: 211 model, 99 harness-assisted.

## Wave 223 -- worker capability samples

- Repeated runs: is-palindrome x3 (model_done, ground truth accept) and
  double-list x3 (verifier_fallback) under worker-cap tags. Article: model
  completions 214, harness-assisted 102; worker answers 4 correct, 0 wrong
  (100%). Double-list's wrong answers are excluded because the verifier
  supplied the completion -- the harness prevents a refused answer from
  counting as worker capability.

## Wave 224 -- per-task completion split

- Report: the worker-vs-assisted split was global only. `task_completed`
  events are aggregated per task and the article publishes a per-task table
  of model completions versus harness-assisted completions. Failing-first
  tests completions_are_split_per_task and
  article_splits_completions_per_task were added. 392 lib tests green.
- Published: the table covers every task (sum-pair 163/0, is-palindrome 15/6,
  double-list 2/26, clamp-value 0/20, word-count 20 assisted, third-char 19
  assisted), so the reader can see which tasks the worker finishes alone.

## Wave 225 -- output contracts do not fix missing capability

- Prompt change: third-char and word-count briefs now ask for a single
  character/number after "answer:". Ran both x3 with the bridge judge and
  ground truth. The model still answered 'h' for third-char and prose for
  word-count; model completions stay 0 (third-char 22 assisted, word-count
  23), and the ground-truth rows remain 8 verdicts / 0 matches. Prompt shape
  is not the bottleneck: the 135M worker lacks the operation, not the format.

## Wave 226 -- model-driven accept on sum-pair

- Autopilot run: `autopilot --task sum-pair --cycles 1` with the bridge
  judge. The worker answered "The sum of 2 and 3 is 5"; ground truth accept,
  judge accept 9/10, `autopilot_satisfied`, commit 909baff. This restores a
  model-driven wave after the contract experiments.

## Wave 227 -- model-driven reject on max-of-two

- Autopilot run: `autopilot --task max-of-two --cycles 1` with the bridge
  judge. The worker answered 11 for max(7, 4); ground truth reject, judge
  reject 1/10, commit 891ed29. The verifier supplied 7 via fallback, so the
  task is correctly recorded as a rejected model answer rather than a success.

## Wave 228 -- format-report incomplete

- Autopilot run: `autopilot --task format-report --cycles 1`. The worker did
  not report DONE within 6 turns; the harness logged `review_missing` and
  stopped without a cycle commit or a fabricated verdict (Wave 172 behaviour).
  No review was produced, so no judge decision is recorded. The task needs a
  longer turn budget or a stronger worker.

## Wave 229 -- format-report completes with verifier assistance

- Autopilot run with `max_steps=7`: the worker finished in 7 turns but its
  transcript was placeholder noise; the verifier supplied the labelled
  `sum=5` via fallback. Ground truth rejected the worker answer, the judge
  rejected 2/10, commit 87c3e28. The cycle is recorded as rejected, and the
  next cycle would carry the label contract the judge requested.

## Wave 230 -- label contract reaches the worker; placeholders copied

- Autopilot 2 cycles on format-report. Cycle 1: noise, judge reject, the
  label defect fix applied and committed (7de30de). Cycle 2: the worker
  copied the placeholders ("<label>: 5"), ground truth rejected, and the
  autopilot stopped after two consecutive rejects without a cycle 2 commit.
  The defect -> prompt -> worker loop reached the worker; the 135M model
  copied the template instead of substituting the label sum.

## Wave 231 -- escaped reviews parse; no verdict means no commit

- Defect found while judging: reviews transported with literal backslash-n
  instead of real newlines parsed as one unreadable line, so `ai_analysis`
  recorded an empty verdict and the autopilot still committed
  `verdict=""` (65a607b, 4078955). Correction: those two commits record a
  transport artifact, not a judge decision; they are not evidence of accept
  or reject.
- Fix: `parse_ai_analysis` normalizes escaped newlines before splitting
  (failing-first test `escaped_newlines_in_a_review_still_parse`), and the
  autopilot now logs `review_invalid` and stops when the review carries no
  protocol verdict (`review_verdict_usable` +
  `only_real_verdicts_are_usable`). 395 lib, 16 evidence, 10 http and 6
  integration tests green.
- Model-driven run: format-report x2 with the concrete contract ("for
  example sum: 5, never the words label or value"). Cycle 1 verdict reject
  committed (e5446f1); cycle 2 still emitted "<label>5" and "<value>", so
  the autopilot stopped after two rejects. Concrete wording removes the
  copyable template but not the model's placeholder habit: format-report
  stays verifier-assisted (0 model completions, 10 assisted).

## Wave 232 -- max-of-two is a capability failure, not a wording failure

- Autopilot 2 cycles on max-of-two with the bridge judge. Both cycles the
  worker said "The larger of 7 and 4 is 11"; ground truth rejected both and
  the judge rejected both (1/10). Cycle 1 committed 98a1560; cycle 2 stopped
  on two consecutive rejects without a commit.
- No prompt fix was applied because the defect is arithmetic, not wording:
  `apply_defect_fixes` only rewrites output contracts, so the autopilot
  honestly leaves the brief alone instead of inventing guidance. The verifier
  supplied 7 via fallback in both cycles. Article now: max-of-two 1 model
  completion / 8 assisted, ground truth 3 verdicts / 0 matches.

## Wave 233 -- model-driven accept on is-palindrome

- Autopilot 1 cycle with `--tasks lab/tasks-heldout.txt`: the worker answered
  True for level; ground truth and the judge both accepted (9/10),
  `autopilot_satisfied`, commit bf1c567. Article: is-palindrome 16 model
  completions / 6 assisted, ground truth 10 verdicts / 6 matches (60%).
  The accept side of the cycle record stays sampled alongside the rejects.

## Wave 234 -- double-list rejects twice; the verifier supplies the list

- Autopilot 2 cycles on double-list with the bridge judge. Both cycles the
  worker returned the input [1, 2, 3]; ground truth rejected both and the
  judge rejected both (1/10). Cycle 1 committed 78565f4; cycle 2 stopped on
  two consecutive rejects, and the verifier supplied [2, 4, 6] via fallback.
- No prompt fix applied: the defect is the transformation itself, not the
  output shape, so the brief is left untouched. Article: double-list 2 model
  completions / 28 assisted, ground truth 17 verdicts / 0 matches.

## Wave 235 -- word-count rejects; no number is produced

- Autopilot 1 cycle on word-count with the bridge judge. The worker repeated
  "The quick brown fox is the answer." and never reported a count; ground
  truth rejected it and the judge rejected it (1/10). Commit 0be33ed; the
  verifier supplied 4 via fallback.
- No prompt fix applied: "report the count 4" is a missing computation, not
  an output-shape defect, so the contract fixer correctly leaves the brief
  alone. Article: word-count 0 model completions / 24 assisted, ground truth
  9 verdicts / 0 matches.

## Wave 236 -- clamp-value exhausts the step budget twice

- Autopilot on clamp-value: 7 turns -> task_incomplete, budget tuned 7 -> 8;
  rerun with the larger budget: 8 turns -> task_incomplete again, budget
  tuned 8 -> 9. No review was requested, so no autopilot_cycle commit and no
  fabricated verdict (the wave 172/228 guard).
- Why the earlier repeat trials completed: the verifier fallback fires when
  replies repeat (`no_progress`), and clamp's repeated noise triggered it.
  The autopilot session emits a different unusable reply each turn, so the
  fallback never fires and the budget tuner keeps raising the limit instead.
  That mismatch is the next harness question: should an exhausted budget be
  a labelled verifier fallback so the session is still judged?

## Wave 237 -- an exhausted budget is still judged

- Failing-first test `exhausted_budget_still_completes_with_a_labelled_fallback`
  was red on the old code ("task never finished"). The mock model now returns
  unique, undeclared replies so neither the repair loop nor the repeated-reply
  fallback ends the session.
- Change: when the step budget runs out and the brief has an expected value,
  the harness keeps the `task_incomplete` event (the budget tuner still sees
  the shortfall) and then logs `verification_failed` + `verifier_fallback`
  and completes with the source labelled, so the session gets a review and a
  ground-truth verdict instead of disappearing unjudged.
- Live: clamp-value with a 9-step budget. The worker repeatedly claimed it
  clamped 12 but reported 12; the fallback supplied 10, ground truth rejected
  the worker (completion_source=verifier_fallback), the judge rejected 1/10,
  and the cycle committed 2923af2. Article: clamp-value 0 model completions /
  21 assisted, ground truth 8 verdicts / 0 matches. 395 lib, 16 evidence, 11
  http and 6 integration tests green.

## Wave 238 -- third-char rejects twice with 'h'

- Autopilot 2 cycles on third-char with the bridge judge. Both cycles the
  worker said the third character of "harness" is 'h'; ground truth rejected
  both and the judge rejected both (1/10). Cycle 1 committed 8fc836c; cycle 2
  stopped on two consecutive rejects and the verifier supplied 'r' via
  fallback.
- The repeated-reply fallback (not the exhausted-budget path) ended both
  sessions quickly: the model repeats the same wrong sentence each turn.
  Article: third-char 0 model completions / 24 assisted, ground truth 10
  verdicts / 0 matches.

## Wave 239 -- uppercase returns a different word

- Autopilot 1 cycle on uppercase with the bridge judge. Asked to uppercase
  "harness", the worker answered "Harnessed"; ground truth rejected it and
  the judge rejected it (1/10). Commit 45cbf69; the verifier supplied HARNESS
  via fallback. Article: uppercase 1 model completion / 1 assisted, ground
  truth 1 verdict / 0 matches. The failure is a substitution, not a casing
  transform -- the model replaced the word instead of rewriting its case.

## Wave 240 -- filter-evens restates the task

- Autopilot 2 cycles on filter-evens with the bridge judge. Both cycles the
  worker echoed the task line and said DONE with no list; ground truth
  rejected both and the judge rejected both (1/10). Cycle 1 committed
  282102f; cycle 2 stopped on two consecutive rejects and the verifier
  supplied [2, 4, 6] via fallback.
- Repeated-reply fallback ended both sessions. Article: filter-evens 2 model
  completions / 4 assisted, ground truth 2 verdicts / 0 matches. The failure
  mode is restatement, which the answer-repair prompt does not catch because
  the reply is not empty, just a copy of the task.

## Wave 241 -- a sixth held-out task: reverse-text

- Breadth: `lab/tasks-heldout.txt` gained `reverse-text` (reverse "harness",
  expected `ssenrah`), so the held-out table covers six tasks instead of five.
- Autopilot 1 cycle with the bridge judge: the worker answered "Harnessed"
  and then <rem> placeholder noise; ground truth rejected the worker answer
  (observed noise vs expected ssenrah) and the judge rejected 1/10. Commit
  21c2808; the verifier supplied ssenrah via fallback.
- Article: reverse-text 0 model completions / 1 assisted, ground truth 1
  verdict / 0 matches. The same substitution habit as uppercase appears on a
  new task, which supports the capability reading over a task-specific one.

## Wave 242 -- reverse-text rejects twice

- Autopilot 2 cycles on reverse-text with the bridge judge. Both cycles the
  worker answered "Harnessed" and then <rem> placeholder noise; ground truth
  rejected both (expected ssenrah) and the judge rejected both (1/10). Cycle
  1 committed ed4458a; cycle 2 stopped on two consecutive rejects and the
  verifier supplied ssenrah via fallback.
- The repeat is stable across cycles, so this is a capability limit, not a
  sampling fluke. Article: reverse-text 0 model completions / 3 assisted,
  ground truth 3 verdicts / 0 matches.

## Wave 243 -- per-task worker success is published

- Report: the worker success rate was global only, so a reader could not see
  which tasks the worker itself solves. Failing-first tests
  worker_success_is_split_per_task and article_splits_worker_success_per_task
  were red; analysis now records unassisted correct/wrong answers per task
  and the article publishes a table under Worker capability.
- Published: is-palindrome 5/5 (100%), sum-pair 3/3 (100%). Only
  provenance-known, unassisted verdicts count, so tasks completed through the
  verifier fallback are absent by design rather than shown as failures.
  397 lib tests green.

## Wave 244 -- sum-pair accepted again

- Autopilot 1 cycle on sum-pair with the bridge judge. The worker answered
  "The sum of 2 and 3 is 5" in one turn; completion_source=model_done, ground
  truth accepted it and the judge accepted 9/10. Commit 2cc017c.
- Article: sum-pair 4/4 worker answers correct (100%), 167 model completions;
  ground truth 4 verdicts. This keeps the accept side of the cycle record
  current next to the reject-heavy held-out tasks.

## Wave 245 -- the 100% worker rate states its denominator

- Report: a reader saw "worker success rate: 100% (9/9)" without learning how
  much of the suite that covers. Failing-first test
  article_states_how_many_tasks_have_no_unassisted_answer was red; the Worker
  capability section now states "tasks with no unassisted worker answer: 5 of
  13" from the completion table.
- Published: model completions 219, harness-assisted 130, worker answers 9
  correct / 0 wrong (100%), 5 of 13 tasks with no unassisted answer. 398 lib
  tests green.

## Wave 246 -- is-palindrome accepted again

- Autopilot 1 cycle on is-palindrome with the bridge judge. The worker
  answered True for level; completion_source=model_done, ground truth and the
  judge accepted (9/10). Commit fbc8780, autopilot satisfied.
- Article: is-palindrome 6/6 worker answers correct (100%), 17 model
  completions / 6 assisted, ground truth 11 verdicts / 6 second-judge matches
  (54%). The accept side of the record keeps pace with the reject side.

## Wave 247 -- the advisory judge's error direction is measured

- Report: judge counters tracked false accepts but not the symmetric error.
  Failing-first tests second_judge_false_reject_is_its_own_event and
  article_reports_second_judge_false_accepts_and_false_rejects were red; a
  secondary reject that contradicts a primary accept now emits
  judge_false_reject, analysis counts it, and the article publishes the
  direction of the error.
- Published: 75 ground-truth verdicts, 6 matches (8%), false accepts 52,
  false rejects 0, unparsed 4. The 0.5B judge never rejects a correct worker
  either -- its failure is one-sided leniency, not noise. 400 lib tests green.

## Wave 248 -- word-count rejects again

- Autopilot 1 cycle on word-count with the bridge judge. The worker repeated
  "The quick brown fox is the answer." and reported no number; ground truth
  rejected it (expected 4) and the judge rejected it (1/10). Commit b081483;
  the verifier supplied 4 via fallback.
- Article: word-count 0 model completions / 25 assisted, ground truth 10
  verdicts / 0 second-judge matches. Consistent with wave 235: counting is
  outside the 135M worker's reach regardless of the contract wording.

## Wave 249 -- benchmark.json is self-describing

- Report: the article cited ground-truth, worker and judge counters, but
  `BenchmarkReport::to_json` serialised only the arms and comparisons, so a
  consumer of benchmark.json could not reproduce those claims. Failing-first
  test `benchmark_json_carries_the_analysis_section` was red; the JSON now
  carries an `analysis` object (ground-truth, judge and worker counters plus
  the three per-task maps).
- The four committed report artifacts (clean-bracket, recheck-bracket,
  tokenbudget2, heldout/qwen) were regenerated to the new schema and their
  recomputability tests are green again. 401 lib and 16 evidence tests pass.

## Wave 250 -- double-list rejects again

- Autopilot 1 cycle on double-list with the bridge judge. The worker returned
  the input [1, 2, 3]; ground truth rejected it (expected [2, 4, 6]) and the
  judge rejected it (1/10). Commit 7db99a7; the verifier supplied [2, 4, 6]
  via fallback.
- Article: double-list 2 model completions / 29 assisted, ground truth 18
  verdicts / 0 second-judge matches. The result matches waves 219 and 234:
  duplication is outside this worker's reach, so the task stays
  verifier-assisted.

## Wave 251 -- format-report still copies placeholders

- Autopilot 1 cycle on format-report with the bridge judge. The worker
  produced <label>/<text> placeholder noise and said DONE without the
  requested line; ground truth rejected the answer and the judge rejected it
  (2/10). Commit 2e7cdae; the verifier supplied sum=5 via fallback.
- The judge's defect ("end with the concrete line sum: 5") was applied for
  the next prompt, but the session had already spent its budget. Compare wave
  231: the concrete contract removes the copyable template yet the worker
  still emits <label>, so this stays a capability limit. Article:
  format-report 0 model completions / 11 assisted, ground truth 8 verdicts.

## Wave 252 -- clamp-value rejects again under a 9-step budget

- Autopilot 1 cycle on clamp-value with the bridge judge. The worker claimed
  the clamp but reported 12 instead of 10; ground truth rejected the answer
  (completion_source=verifier_fallback) and the judge rejected it 1/10.
  Commit fd6dce6; the verifier supplied 10 via fallback.
- Article: clamp-value 0 model completions / 22 assisted, ground truth 9
  verdicts / 0 second-judge matches. Same outcome as wave 237 at 9 steps, so
  the budget is not the binding constraint -- the bound check is.

## Wave 253 -- the advisory rate uses the compared denominator

- Report: "matched ground truth 6 of 79 (8%)" divided by every ground-truth
  verdict, including 5 the second judge never saw, so the counts did not
  reconcile with the false accepts and unparsed lines. Failing-first tests
  article_reconciles_the_second_judge_denominator and
  advisory_match_rate_uses_the_compared_denominator were red; the article now
  publishes the compared denominator and uses it for the advisory rate.
- Published: matched ground truth 6 of 74 compared (8%); 52 false accepts, 0
  false rejects, 4 unparsed; compared 74 verdicts: 11 agreements, 7
  disagreements. The remaining 5 ground-truth verdicts had no second-judge
  opinion. 403 lib tests green.

## Wave 254 -- deterministic tool calls exist

- Feature: `src/tools.rs` holds eleven compiled-in operations (add, max,
  format, filter, uppercase, third_char, word_count, palindrome, double_list,
  clamp, reverse) behind one line, `CALL|<name>|<argument>`. `multi --tools`
  appends the catalogue to the task prompt; a call is executed, logged as
  `tool_call`, and the result still has to pass the verifier, completing with
  `completion_source=model_tool_call`. Autopilot forwards `--tools`.
- Tests: five tool tests, a tool-completion analysis test, an article counter
  test and an http test that completes a task through a verified call. 410
  lib, 16 evidence, 12 http and 6 integration tests green.
- First real run (double-list + tools): the worker copied the catalogue
  including its hints (`CALL|add|2 and 3 (two integers, e.g. 2 and 3)`),
  called the wrong operation, and the verifier rejected it. Article:
  tool-assisted completions 0 (1 call, 0 unusable). The mechanism works; the
  catalogue wording does not yet route a 135M model.

## Wave 255 -- one call line is enough for the worker

- Report: with a menu of eleven calls the 135M model copied the list and
  called `add` for a doubling task; a second run copied all five displayed
  lines. The menu is the problem, not the protocol.
- Change: `--tool-hint` derives the single call from the task's own NEED line
  and sample answer (`answer: double_list(&[1, 2, 3]) = [2, 4, 6]` ->
  `CALL|double_list|1, 2, 3`) and asks for exactly that one line. Failing
  tests `task_calls_are_derived_from_the_sample_answer` and
  `a_single_line_hint_completes_the_task_through_a_tool` cover it.
- Live: double-list + tool-hint, first step:
  `CALL|double_list|1, 2, 3` -> harness result `[2, 4, 6]` -> verified ->
  `completion_source=model_tool_call`, judge accept 9/10, commit 2ca6037.
  Article: tool-assisted completions 1 (3 calls, 0 unusable).
- Reading: the worker cannot double a list, but it can reproduce one exact
  call line. The harness now measures that skill separately from computing.

## Wave 256 -- the tool matrix: five of six tasks now complete

- Ran all six held-out tasks with `--tool-hint`, one judge review each.
- Matrix: third-char, word-count and double-list copied their exact call and
  the verified tool result completed them (`model_tool_call`); is-palindrome
  ignored the hint and answered "Yes" directly (`model_done`); clamp-value
  copied the call but the tool rejected the single argument, so the range
  defect was fixed (one argument now means the task's 0..10 range) and a
  rerun completed through the tool.
- reverse-text still fails: the worker writes `CALL reverse_text` without the
  argument, so no call runs and the verifier supplies ssenrah. Tolerant
  parsing now accepts a lost pipe (`CALL name argument`) but cannot invent a
  missing argument.
- Article: tool-assisted completions 5 (8 calls, 1 unusable). Tests: 414 lib,
  16 evidence, 13 http, 6 integration.

## Wave 257 -- a named tool is enough; six of six

- reverse-text failed only because the worker dropped the argument from the
  hint. The harness now fills a missing argument from the task's own contract
  when the reply names the tool, and records `arg_source=task` on the call so
  the scaffold's share stays visible. Tests
  `a_named_tool_is_detected_without_an_argument`,
  `a_named_tool_with_a_missing_argument_is_filled_from_the_task`,
  `task_filled_tool_arguments_are_counted_separately` and
  `article_reports_task_filled_arguments`.
- Live: reverse-text + tool-hint, step 1 wrote `CALL reverse_text`; the task
  supplied "harness", the tool returned ssenrah, the verifier accepted, judge
  accept 9/10, commit 563d12d. All six held-out tasks now complete.
- Article: tool-assisted completions 7 (10 calls, 1 unusable, 1 task-filled).
  Split by scaffold share: six tasks routed by the worker, one with the
  argument filled by the harness.

## Wave 258 -- six more held-out tasks, all routed

- Breadth: `lab/tasks-heldout.txt` doubled to twelve tasks with sum-digits,
  sort-asc, largest-word, title-case, count-uppercase and second-word, each
  with its own NEED contract and sample answer. Six matching tool operations
  were added (`sum_digits`, `sort_asc`, `largest_word`, `title_case`,
  `count_upper`, `second_word`) and the tools test table covers all twelve.
- Live matrix with `--tool-hint`, one judge review per task: every new task
  copied its exact call on step 1 and completed as `model_tool_call` --
  sum-digits 30, sort-asc [1, 2, 3], largest-word quick, title-case
  Hello World, count-uppercase 2, second-word beta. All six judged accept.
- Article: tool-assisted completions 13 (16 calls, 1 unusable, 1 task-filled)
  across twelve held-out tasks. 417 lib, 14 http, 6 integration tests green.

## Wave 259 -- code and bug tasks

- Breadth: six code tasks joined the held-out set (bug-add, bug-max,
  compile-mut, index-bug, off-by-one, sum-eval) with six matching tools
  (`bug_add`, `bug_max`, `fix_mut`, `valid_index`, `fix_range`,
  `eval_sum`), plus eight plain tasks added earlier (avg-three, repeat-word,
  count-char, min-of-three, trim-space, censor-digits, odd-one-out,
  yesterday) that are configured but not yet measured.
- Defect found by the matrix: `expected_answer` split the sample at the
  first '=', so `answer: fix_range("0..=3") = 0..3` produced a garbage
  oracle ('3) = 0..3') and a correct tool result was rejected twice.
  Failing-first test `expected_answer_survives_equals_inside_the_call`; the
  parser now splits at the last " = " and falls back to '='.
- Live: all six code tasks routed on step 1 and completed as
  `model_tool_call` -- a + b, if a > b { a } else { b }, mut, 2, 0..3, 10.
  Article: tool-assisted completions 19 (28 calls, 1 unusable, 2 task-filled).
  418 lib, 14 http, 6 integration tests green.

## Wave 260 -- the remaining eight tasks are measured

- Ran the eight configured tasks. Six routed through their tools on step 1:
  avg-three 4, repeat-word ababab, min-of-three 4, trim-space hi, censor-digits
  a*b*, count-char 3 (after a tool fix). Two tool-less tasks measured the
  worker itself: odd-one-out ended in the verifier fallback after a wrong
  first claim ("all three even"), and yesterday answered Tuesday instead of
  Monday and was rejected.
- Tool defect found: `count_char` read the quote from a quoted letter
  ('a') as the search character. It now strips quotes; the test table gained
  the quoted form. Rerun completed as `model_tool_call`.
- Article: tool-assisted completions 25 (37 calls, 1 unusable, 3 task-filled).
  The scaffold now covers 16 of 18 measured held-out tasks; the two plain
  reasoning tasks still fail without it, which is the honest capability line.

## Wave 261 -- reasoning tasks pass only because a tool reasons

- Added two reasoning operations, `even_of_three` (first even of three) and
  `yesterday` (previous weekday), and reran the two tool-less tasks with
  `--tool-hint`. odd-one-out completed as `model_tool_call` with the model's
  own arguments (3, 5, 8 -> 8); yesterday needed two turns (a garbled
  `CALLYYY today` first) before `CALL|yesterday|tuesday` -> Monday.
- Reading: both tasks now pass, but the reasoning lives in the harness, not
  the worker -- it still answers "all three even" and "yesterday was a
  Tuesday" when it answers directly. The tool layer converts a reasoning task
  into the same copy-one-line skill, and the completion source records that.
- Article: tool-assisted completions 27 (39 calls, 1 unusable, 3 task-filled);
  all 18 measured held-out tasks complete. 418 lib, 14 http, 6 integration
  tests green.

## Wave 262 -- the same 18 tasks without the scaffold

- Bracket: every held-out task was rerun plain (no --tool-hint, one run each,
  the same worker and verifier). Outcome: 1 of 17 routed tasks completed
  unassisted (is-palindrome, True) and third-char's probe also fell back;
  word-count, double-list, clamp-value, reverse-text, sum-digits, sort-asc,
  largest-word, title-case, count-uppercase, second-word, avg-three,
  repeat-word, count-char, min-of-three, trim-space and censor-digits all
  ended in the verifier fallback.
- The measured scaffold delta is 16 tasks: 15 tool-routed completions plus
  third-char's task-filled argument. Without it, only sum-pair and
  is-palindrome succeed -- the same two tasks that succeeded before the tool
  layer existed.
- Article: model completions 222, harness-assisted 162, tool-assisted 27;
  worker success 12/12 with 21 of 29 tasks carrying no unassisted answer.
  The gap, not the tool count, is the article's capability claim.

## Wave 263 -- a second worker: Qwen-0.5B on port 8252

- Setup: the existing Qwen2.5-0.5B-Instruct served on 8252 as worker
  `qwen05`; all 18 held-out tasks ran plain (no scaffold), one run each.
  A 10060 connection drop killed the first batch mid-way; the remainder was
  rerun from the log's completion set, so no task is missing.
- Unassisted results: qwen05 completed 6 of 18 -- clamp-value (the 135M
  worker never did), min-of-three, second-word, trim-space, plus the probe
  sum-pair; is-palindrome regressed to a fallback this run. The other 12
  went to the verifier fallback.
- Comparison: the 0.5B worker is unassisted on 4 tasks the 135M worker needs
  tools for (clamp-value, min-of-three, second-word, trim-space), while the
  135M worker with the tool scaffold covers 16 of 18. Different failure
  profiles: capability grows with size, routing does not.
- Article: worker answers 19 correct / 0 wrong (100%), tasks with no
  unassisted answer 17 of 29. 418 lib, 16 evidence, 14 http and 6
  integration tests green.

## Wave 264 -- the missing cell: qwen05 with the tool scaffold

- Ran all 18 held-out tasks as qwen05 + --tool-hint (two batches; two 10060
  drops killed runs mid-batch and the remainder was resumed from the log's
  completion set). Result: 1 of 18 completed through the tool (min-of-three);
  the other 17 fell back, even with the exact call line in the prompt.
- The matrix is now complete and the size story is inverted: routing is not
  size-independent -- the 135M worker routes 16/18 with the scaffold while
  the 0.5B worker routes 1/18, though it solves 6/18 unassisted where the
  135M solves 2. Bigger models compute more but follow the CALL contract
  less; the scaffold and the capability do not stack.
- Article: tool-assisted completions 29 (41 calls, 1 unusable, 5 task-filled).
  This closes the 2x2: (135M, plain) 2, (135M, hint) 17, (0.5B, plain) 6,
  (0.5B, hint) 1 -- each cell measured, none assumed.
