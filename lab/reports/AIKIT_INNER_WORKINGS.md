# AIKit Inner Workings — Strengths, Gaps, Bugs and Fixes

**Scope.** This report covers the two layers actually exercised in this session:
(1) the parent AIKit governance/delivery system at `E:/CodingWorkspace/ProgramFiles/AIKit`,
and (2) the self-evolving experiment `projects/harness-lab`.
**Evidence basis.** 87 journaled waves in `lab/waves.md`, committed artifacts under
`lab/reports/`, 212 unit tests, 14 committed-evidence tests, 135 Rust test files,
and the verification commands at the end of this document. Every claim below is
either a committed artifact/test name or a reproducible command; no uncommitted
verdict is presented as a result.

---

## 1. How the system is put together

### 1.1 Parent layer — AIKit as an operating system for agents
- **Single source of truth.** `GUIDELINES.md` holds PRINCIPLE-000..019 in five phases
  (meta-governance, pre-flight, architecture, verification, delivery). Tier-1 copies
  (e.g. `AGENTS.md`) are generated, not authored. Conflicts resolve by rule order R6;
  a rule edit must re-check every citing principle (R3).
- **Runbook.** `.agents/skills/aikit/SKILL.md` is the operational command matrix:
  cold-start resume, track classification (A/B/C), pre-flight/post-flight checklists,
  principle sync, knowledge/AST sync, the pre-commit triad (tests + gates + diff),
  conventional commits with explicit staging, and non-destructive recoil.
- **Runtime.** Pure Rust, seven crates (`aikit-sys`, `aikit-ledger`, `aikit-projects`,
  `aikit-gates`, `aikit-reforge`, `aikit-licensing`, `aikit-cli`) with a prebuilt
  Windows binary; zero Python runtime for the governance CLI itself.
- **Durable state.** `.agents/task_ledger.json` (checkpoints, owner, lease, phase),
  `knowledge/` (architecture, data models, state machines, codebase map, append-only
  ADR register `decisions.md`, index), and `reports/` / `runs/`.
- **Cold-start contract.** `README.md` carries a 30-second quick reference and a
  command/gate matrix. Standing policy lives in `knowledge/decisions.md` (ADR-338
  push authorization, ADR-339 analyze-first); it outranks chat history.

### 1.2 Experiment layer — `projects/harness-lab`
A Rust harness that runs small local models against tasks, extracts a
`NEED|name|fn(args)->ret|body|why` protocol, synthesizes and conformance-checks
functions, measures before/after brackets, and commits every cycle.

Modules and roles:
| Module | Role |
|---|---|
| `events.rs` | append-only JSONL log, the single source of observed truth |
| `needs.rs` | protocol parsing, malformed/truncated lines, completion signals |
| `answer.rs` | result extraction and substantive-summary classification |
| `harness.rs` | conformance gate, capability derivation, evidence citation checks |
| `core.rs`, `round.rs` | probe/evolve/answer rounds, repair turns, long-task completion |
| `bench.rs` | arm summaries, before/after comparison, verdicts, article trend |
| `analyze.rs` | findings, stagnation, cap rate, capability evidence selection |
| `quality.rs` | orphaned-test and test-reference coverage gates |
| `revision.rs`, `defaults.rs`, `prompt.rs`, `judge.rs`, `model.rs`, `http.rs` | git commits, timeouts, briefs, judge bridge, model I/O |
| `verify.rs`, `tasks.rs`, `state.rs`, `ports.rs`, `json.rs` | compile gate, task parsing, state, ports, JSON |

Two OpenAI-compatible local model endpoints are served by
`tests/support/local_model_server.py`: SmolLM2-135M-Instruct on `:8250` and
Qwen2.5-0.5B-Instruct on `:8251` (selected by `HARNESS_MODEL_DIR`).

### 1.3 Judge role (binding, durable)
Per `projects/harness-lab/AGENTS.md`, G-028 in `.aikit/guidelines.md` and README,
the judge is **the agent the operator is speaking with** — in this session
`hy4 flash free` / `opencode`. `live_judge.py`, `judge_bridge.py` and
`judge*.txt` are fixtures/relays for manual or scripted runs; they must not replace
the speaking agent in a real autonomous run. The cold-start brief states this
explicitly so no new session needs a human reminder.

### 1.4 Measurement loop (G-013/G-014)
1. baseline in its own conversation; 2. edit the harness; 3. identical tasks in a new
conversation; 4. `benchmark` compares only same-model, same-task legs; 5. a verdict
(`Adopt`/`Reject`/`NoChange`/`Unstable`/`Incomparable`/`InsufficientData`/`Uncommitted`)
is emitted with a reason and a recomputable raw log. Gates refuse verdicts on
different tasks, fewer than two rounds, dirty or identical revisions, and >3x
timing spread.

---

## 2. Strengths

1. **Auditability by construction.** Append-only JSONL events; generated benchmark
   tests embed real logged lines (wave 78); committed verdicts are byte-for-byte
   recomputable from committed raw logs (clean-bracket, tokenbudget2, recheck-bracket,
   held-out qwen, 44% cap rate, realmodel timings, evidence citations).
2. **Failing-first discipline.** Every behaviour change in waves 72-87 landed with a
   red pure test first. The harness cannot be "fixed" by weakening a test.
3. **Pure, I/O-free gates.** Conformance, citation support, verdict logic, coverage
   and quality gates are deterministic string/AST functions, cheap to test and
   immune to model variance.
4. **Honest negative results.** The held-out cross-model bracket reported Qwen success
   50% -> 0% (`Reject`) and was committed rather than hidden; no generalization claim
   was made. "InsufficientData" is preferred to a forced Adopt.
5. **Defence in depth.** The same invariant is often checked at two layers (e.g.
   keyword names in both protocol parsing and conformance; removal tombstones in both
   registry/compile gate and evidence snapshots).
6. **Governance integration.** Principle sync, knowledge freshness, secret scan,
   reachability shield, explicit staging and conventional commits keep the lab inside
   the parent system's delivery rules rather than beside them.
7. **Self-describing judge role.** The cold-start brief and durable docs make the
   speaking agent the judge across sessions; fixtures cannot silently take over.
8. **Fast local iteration.** 135M/0.5B local models on fixed endpoints make full
   cycles repeatable in seconds-to-a-minute without external API dependence.

---

## 3. What needs improvement / change

1. **Trend claims pool heterogeneous judges and models.** The article currently reads
   `155 waves: score 6 -> 5 (degrading)`; those scores come from `self`, bridge,
   judge-file and different workers. Direction across incomparable judges is not
   evidence of degradation. The token trend was fixed (wave 85) to ignore unmeasured
   waves; the score trend still needs the same qualification.
2. **No cross-model generalization has been demonstrated.** The only real-model
   Adopt brackets are two-task SmolLM2 brackets; the held-out Qwen bracket rejected
   the evolved capabilities. A pre-registered, multi-round held-out bracket that
   reaches `Adopt` on both models is still the strongest missing experiment.
3. **Evidence hygiene is manual.** `lab/` is gitignored, so every artifact must be
   force-added. A future wave can forget; the guard tests catch known artifacts but
   not an arbitrary new claim.
4. **Generated benchmark tests are numerous and mostly no-op.** 135 test files with
   hundreds of autopilot-cycle tests increase suite time and can hide the meaningful
   committed-evidence tests. A periodic consolidation (keeping the committed-evidence
   tests and a few representative generated tests) would help.
5. **Live bridge judge remains latency-bound.** A stable always-on speaking-agent
   judge process does not exist; most cycles used `--judge-file`. The role is correct
   in docs, but more cycles should exercise the real bridge path.
6. **Raw-string handling in `strip_noise`.** Wave 76 added `/* */` block comments;
   Rust raw strings (`r#"..."#`) can still contain a fake call site that survives
   comment stripping. This is a plausible next coverage-gate gap.
7. **Parent-repo governance state is drifting.** At report time the parent working
   tree has modified `task_ledger.json`, `knowledge/*`, delegate.rs tests and a
   prebuilt binary. These are not from the lab waves, but the split means lab work
   does not update the parent ledger/knowledge in the same commit.

---

## 4. Gaps, bugs and fixes (waves 72-87)

Each entry names the failing-first test that was red before the fix.

| Wave | Bug / gap | Fix |
|---|---|---|
| 72 | `cap hit in 44%` not recomputable | committed `lab/reports/long-task-cap/events.jsonl` |
| 73 | `capability_declared` accepted names from `function_rejected` | `capability_declared_ignores_rejected_capabilities`: kind-gated keys |
| 74 | git timeout classified fatal; empty judge review counted as evidence | `timeout_is_retryable_git_error`, `git_timeout_is_transient_and_retried`, `prompt_text_protocol_examples_do_not_count_as_a_review`; `GIT_TIMEOUT_SECS = 10`; review-field check |
| 75 | hash stubs and removal tombstones ignored by capability predicate | `capability_declared_rejects_hash_stub_capabilities`, `capability_declared_respects_removal_tombstones`; generated stub evidence sanitized |
| 76 | block comments hid orphaned tests; wrong-keyword lines invisible to protocol | `block_comment_mention_cannot_hide_an_orphaned_test`, `wrong_keyword_declaration_is_malformed`, `wrong_keyword_line_drives_targeted_protocol_retry` |
| 77 | substantive `DONE|result` flagged as false completion | `substantive_answer_with_done_is_not_a_false_completion` |
| 78 | generated tests fabricated `functions_added` lines (circular proof) | `generated_capability_evidence_must_come_from_the_logged_cycle`; `logged_capability_evidence` selects real lines |
| 79 | evidence snapshots dropped withdrawal tombstones | `logged_capability_evidence_keeps_withdrawal_tombstones` |
| 80 | held-out cross-model experiment; Qwen `Reject` 50%->0% | committed raw log + `heldout_qwen_bracket_records_no_generalization_gain`; no gain claimed |
| 81 | malformed `NEED_none` retry never taught the exact sentinel | `malformed_need_none_retry_teaches_the_exact_sentinel` |
| 82 | field name as a JSON *value* certified a citation; two verdicts had no raw log | `evidence_supported_requires_a_logged_field_key`; `tokenbudget2_adopt_is_recomputable_from_committed_raw_log`, `recheck_bracket_reject_is_recomputable_from_committed_raw_log` |
| 83 | quality gains exported but never credited | `tool_call_gain_is_a_verdict_signal`, `echo_drop_is_a_verdict_signal` -> Adopt with accurate reasons |
| 84 | bare `FINISHED` extracted as an answer; `check-tests` was vacuous | `finished_marker_is_not_an_extracted_answer`; `untested_public_function_is_reported` (definition lines removed from corpus) |
| 85 | token trend used unmeasured (0) waves; `FINISHED` still blocked repair | `trend_summary_ignores_unmeasured_token_waves`; `bare_finished_marker_is_not_a_completion_signal` |
| 86 | Rust keywords became capabilities; `pub(crate) fn` invisible to coverage | `rejects_rust_keyword_function_names`, `conformance_rejects_reserved_keyword_name`, `untested_pub_crate_function_is_reported` |
| 87 | self-citation certified itself; held-out verdict not byte-recomputable; named signatures bypassed duplicate-parameter gate | `citation_cannot_be_supported_by_its_own_review_line`, `heldout_qwen_verdict_is_recomputable_from_committed_raw_log`, `conformance_rejects_duplicate_parameters_in_named_signature` |

Common failure pattern: a predicate checks a *token* anywhere in a line instead of
checking the *kind/key/field* that gives the token meaning, or a corpus contains the
very definition it is supposed to test. The recurring fix is to narrow the corpus
and require a real key/kind/measurement.

---

## 5. Verification commands (reproduce the current state)

```powershell
cd E:/CodingWorkspace/ProgramFiles/AIKit/projects/harness-lab
cargo test --lib                       # 212 passed
cargo test --test committed_benchmark_evidence  # 14 passed
cargo run --quiet -- check-tests       # every named function has a test reference
cargo run --quiet --bin compile_check -- --dir lab --verify lab/compose-tasks.txt
# gates: report_add("sum", 2, 3) = sum=5 ; finalize_labelled_answer("sum", 5) = answer: sum=5
cargo run --quiet -- autopilot --dir lab --endpoint http://127.0.0.1:8250/v1/chat/completions --api openai --models llama --task sum-pair --cycles 1 --timeout 600 --judge-file lab/judge-compose.txt
```

Parent-level gates (unchanged by these waves): `cargo test --manifest-path rust/Cargo.toml --workspace`,
`aikit sync-principles --check`, `aikit update-kb --check`, `aikit disruption-recovery --audit`.

---

## 6. Bottom line

AIKit's core strength is that it turns governance rules into executable, cheap gates
and treats the append-only log as the only admissible evidence. The harness-lab
extension adds a disciplined failing-first loop and refuses to publish a verdict it
cannot recompute. Its main remaining weakness is not a single bug but a class of
claim-boundary problems: metrics and trends are sometimes computed over data that
does not support them, and coverage/citation checks have repeatedly been found
vacuous until narrowed. The wave process is effective at finding and fixing exactly
these, but the headline self-improvement claim still lacks a cross-model held-out
Adopt result.

---

## Post-report updates (waves 89-91)

Three items listed in section 3 have since been fixed and are no longer open:

- **Score trend pooling judges** (wave 89): `AutopilotCycle` now carries judge
  identity from the preceding `ai_analysis` event; mixed judges render
  `(uncomparable judges)` while homogeneous runs keep their direction.
- **Token trend pooling judges** (wave 91): the same qualification now applies
  to token cost. The article reads `score 6 -> 5 (uncomparable judges),
  tokens 830 -> 380 (uncomparable judges)` rather than claiming degradation
  and shrinking cost from different raters.
- **Raw strings in `strip_noise`** (wave 89): `r"..."`, `r#"..."#` and
  `br#"..."#` are skipped through their matching delimiters, so a quoted
  fake call site cannot hide an orphaned test.

Additional coverage-gate hardening in waves 90-91: bare protocol markers
(`NEED`, `SCORE`, `VERDICT`, `EVIDENCE`, `TOOL`) are no longer extracted as
answers; `pub(super)`, `pub(in crate::x)`, `pub async`, `pub const` and
`async fn` definitions are now named and checked; and `_` is rejected as a
function name. Current gate state: 220 lib tests, 14 committed-evidence
tests, 6 integration tests, all green at commit `8ede08e`.

## Post-report updates (waves 89-102)

Recurring theme: predicates that check a token anywhere in a line, or a
corpus that contains its own subject, keep producing false certifications.
Each item below was caught by a red pure test before the fix:

- **Raw strings** in `strip_noise` (89) and comment/string coverage in
  `untested_functions` (98) can no longer fake call sites or test references.
- **Judge identity** now qualifies both score and token trends (89/91/97)
  and repeated-review counts (95). The article no longer calls mixed raters
  'degrading', 'shrinking', or one template-driven judge.
- **Completion honesty**: substantive DONE results (77), bare FINISHED (84/85),
  echoed DONE instructions (95), prose DONE claims (96), and false completions
  (92) are classified correctly; completion sources use logged recovery
  events (93) and the article exposes `capability_verified` (94).
- **Capability evidence**: real cycle logs (78), removal and rejection
  tombstones (79/99), hash stubs and withheld specs (73/75), keyword and
  wildcard names (86/91), the `fn` keyword boundary (97/99), and signature
  name matching (98) all gate synthesis and generated benchmark tests.
- **Verdict honesty**: quality gains earn Adopt (83), NoChange never calls
  a quality delta caching (92/101), cap-hit rises Reject (100/101),
  and `cap_rate_delta` is published in `benchmark.json` (101).
- **Answer honesty**: protocol markers (90), bare numerics (93), and
  placeholder final answers (94) no longer inflate `answer_rate`.
- **Auditability**: older verdicts have committed raw logs (82), held-out
  verdicts recompute (87), and self-citations or empty field values (87/102)
  cannot certify a judge's own evidence claim.

Current gate state after wave 101: 242 lib tests, 14 committed-evidence
tests, 6 integration tests, `check-tests`, and the compile gate all green.
The headline self-improvement claim is still narrow: the only clean real-
model Adopt is a two-task llama bracket, and the held-out Qwen bracket
rejected the evolved capabilities (50% -> 0%). No generalization claim is made.
