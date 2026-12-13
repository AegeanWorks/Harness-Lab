<p align="center"><img src="assets/social-preview.svg" alt="Harness-Lab social preview" width="100%"></p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white&labelColor=0B1220" alt="Rust">
  <img src="https://img.shields.io/badge/Python-3776AB?style=flat-square&logo=python&logoColor=white&labelColor=0B1220" alt="Python">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AL--1.1-22D3EE?style=flat-square&labelColor=0B1220" alt="License AL-1.1"></a>
  <img src="https://img.shields.io/badge/AIKit-integrated-6F42C1?style=flat-square&labelColor=0B1220" alt="AIKit integrated">
  <img src="https://img.shields.io/badge/status-archived-8B5CF6?style=flat-square&labelColor=0B1220" alt="Archived">
  <a href="https://github.com/AegeanWorks/Harness-Lab"><img src="https://img.shields.io/badge/GitHub-Harness--Lab-181717?style=flat-square&logo=github&logoColor=white&labelColor=0B1220" alt="GitHub"></a>
</p>

<h1 align="center">Harness-Lab</h1>

<p align="center"><sub>Rust · protocol-aware and blind agent experiments · archived</sub></p>

An evolving harness test bed. Two experimental conditions:

> **Archived**: The history audit finished: reforge run-1 reviewed all 817 commits across 18 stages, so the experiment is closed and no further harness work is planned. (archived 2026-12-13). This project is read-only; its GitHub repository is archived.

1. **Protocol-aware** — the agent sees the task *and the current function
   inventory*, declares needed functions as `NEED|...` lines, gets them
   synthesized, then answers. Every phase is measured and logged.
2. **Blind** — the agent is told **only the work**. No harness, no inventory,
   no protocol. A separate AI call then reviews its answer and reports what
   the harness should add, remove, edit, fix, plus strengths, gaps, bugs and
   the evidence behind each claim.

Rust, standard library only, GNU toolchain (`rust-toolchain.toml`). No
dependency on `anvil`. Rules for agents live in `.aikit/guidelines.md`
(G-001..G-028). Start every agent session with `cargo run -- help`.

## Cold-Start Quick Reference

- **Runtime Prerequisites**: stable Rust with the `stable-x86_64-pc-windows-gnu` channel pinned by `rust-toolchain.toml`; Python 3.10 or newer only for `analysis/matrix.py`.
- **Canonical Regression Shield Gate**:
```bash
cargo +stable-x86_64-pc-windows-gnu test
```

## What's Inside

```text
├── .aikit/ <- project rules, ADRs and cockpit state
├── .gitignore
├── AGENTS.md <- judge role and default working mode
├── analysis/ <- reproducible scoring scripts and their tests
├── assets/ <- brand logo and social preview
├── autopilot_state.json <- last autonomous cycle snapshot
├── Cargo.lock
├── Cargo.toml
├── docs/ <- full guideline rationale
├── harness_config.json
├── lab/ <- append-only evidence and experiment files
├── LICENSE
├── README.md
├── rust-toolchain.toml
├── src/ <- pure core plus imperative shell
├── tasks.txt <- built-in task briefs
└── tests/ <- architecture, integration, HTTP and generated bench tests
```

## The non-negotiable measurement loop (G-013, G-014)

Every harness change is bracketed:

```bash
# 1. baseline, in its own conversation
cargo run -- sweep --dir lab --endpoint http://127.0.0.1:11434 \
  --api ollama --models model-a,model-b --tasks tasks.txt --tag before
# 2. edit the harness
# 3. identical tasks, new conversation
cargo run -- sweep --dir lab --endpoint http://127.0.0.1:11434 \
  --api ollama --models model-a,model-b --tasks tasks.txt --tag after
cargo run -- benchmark --dir lab
```

A verdict is only reported for a `before`/`after` pair of the **same model and
same task set**; anything else is `Incomparable` or "no pair yet". Each model
gets its own `conversation` id, and before/after phases never share one.

## Wire formats

- Agent needs: `NEED|name|signature|body|why` (prose allowed around it).
- AI review: `VERDICT|<accept|reject|revise>|<reason>`, `SCORE|<0-10>|<reason>`,
  `CONFIDENCE|<0-100>`, `NEED|<capability>|<why>`, `DROP|<element>|<why>`,
  `EDIT|<element>|<new behaviour>|<why>`,
  `DEFECT|<observed>|<expected>|<blocker|major|minor>`,
  `STRENGTH|<what works>|<evidence>`, `RISK|<risk>|<mitigation>`,
  `EVIDENCE|<log field or observation>`.

Protocols are parsed purely; raw responses are always logged verbatim.

## Commands

```bash
cargo test
cargo run -- help                         # agent operating guide
cargo run -- init   --dir lab          # one lab only (G-025); experiments in lab/<name>/
cargo run -- tasks
cargo run -- run    --dir lab --task sum-pair --model local-x \
                    --probe probe.txt --answer answer.txt   # scripted
cargo run -- run    --dir lab --task sum-pair --model local-x \
                    --endpoint http://127.0.0.1:11434 --api ollama
cargo run -- demo   --dir lab --model local-alpha
cargo run -- test-new --dir lab --name my-case     # manual fixture
cargo run -- test-list --dir lab
cargo run -- test-run --dir lab --name my-case --tag before
cargo run -- sweep  --dir lab --endpoint http://127.0.0.1:11434 \
                    --api ollama --models a,b --tag before|after
cargo run -- blind  --dir lab --endpoint http://127.0.0.1:11434 \
                    --models a,b --analyzer-model judge [--analyzer-endpoint url]
cargo run -- multi  --dir lab --endpoint http://127.0.0.1:11434 \
                    --models a --task my-long-task [--max-steps 12] \
                    [--answers answers.txt | --answer-model helper | --answer-model self] \
                    [--analyzer-model judge | --analyzer-model self]
cargo run -- test-new --dir lab --name long-case --steps 3
cargo run -- test-multi --dir lab --name long-case --tag before
cargo run -- autopilot --dir lab --endpoint http://127.0.0.1:8250/v1/chat/completions \
                       --api openai --models llama --task my-long-task \
                       --cycles 2 --analyzer-model self --answer-model self \
                       --judge-file reviews.txt   # or --judge-command "python judge.py"
# Each cycle commits lab/article.md, lab/backlog.md, a benchmark test and state.
cargo run -- report --dir lab [--json]
cargo run -- analyze --dir lab
cargo run -- benchmark --dir lab [--json] [--write]   # lab/benchmark.json
cargo run -- article --dir lab --out lab/article.md --title "Notes"
cargo run -- repeat --dir lab --tasks tasks.txt --task my-long-task --repeats 5
cargo run -- check-tests                   # G-027: every function has a test
```

`--api` accepts `ollama` (`/api/generate`, `response` field) or `openai`
(`/v1/chat/completions`, `choices[].message.content`). `--timeout` sets socket
seconds. `--conversation` overrides the generated conversation id.

## Architecture

- **Functional core** (`core.rs`, `state.rs`, `needs.rs`, `harness.rs`,
  `bench.rs`, `analyze.rs`, `json.rs`, `prompt.rs`): pure; no fs/env/process/
  net/clock. `tests/suite/architecture.rs` enforces it.
- **Pure decision helpers** (`answer.rs`, `defaults.rs`, `tasks.rs`, `tools.rs`,
  `verify.rs`): parsing, scoring, task and verification logic; `lib.rs` is the
  crate root.
- **Imperative shell** (`round.rs`, `http.rs`, `model.rs`, `ports.rs`,
  `events.rs`, `wait.rs`, `judge.rs`, `revision.rs`, `quality.rs`, `main.rs`,
  `bin/compile_check.rs`): model calls, clock, registry mutation, log writes,
  CLI and the compiler check.
- **Explicit state machines**: round (`Idle -> Probing -> Evolving ->
  Answering -> Logged`, `Failed`/`Reset`) and blind (`Idle -> Solved ->
  Judged -> Logged`). Illegal transitions are rejected.
- **Typed failures** `core::Failure::{Adapter, Decision}` produce
  `round_failed` events.
- **Extension points** `ModelAdapter`, `EvidenceSink`, `FunctionSynthesizer`.

## Self-audit (recorded, not just claimed)

| Question | Where it is satisfied |
|---|---|
| Can core business logic run without DB/network/filesystem/UI? | `src/core.rs`, `state.rs`, `needs.rs`, `harness.rs`, `bench.rs`, `analyze.rs`, `json.rs`, `prompt.rs` are pure; `tests/suite/architecture.rs` scans them for `std::fs/env/process/net/time`. |
| Can important decisions be tested with ordinary input/output tests? | Hundreds of unit tests on pure functions (protocol parsing, deltas, median, verdicts, AI review); integration, HTTP and generated cycle benchmarks cover the rest. |
| Are side effects visible at architectural boundaries? | `src/round.rs` owns model calls, clock, registry mutation and evidence writes; `src/main.rs` owns files and CLI. |
| Are dependencies explicit, not hidden? | `run_round` receives adapter, sink and synthesizer as parameters; no globals. |
| Are workflows valid states with well-defined transitions? | `state.rs` defines round and blind machines; illegal transitions are rejected. |
| Are invalid transitions rejected deliberately? | `transition`/`blind_transition` return typed errors; tested. |
| Are failures modeled explicitly? | `core::Failure::{Adapter, Decision}` → `round_failed` event with kind/phase/reason. |
| Can infrastructure be replaced without changing domain rules? | `ModelAdapter`, `EvidenceSink`, `FunctionSynthesizer` ports; scripted and HTTP adapters coexist. |
| Is orchestration thin and predictable? | `round.rs` is a linear probe → decide → evolve → answer → log sequence. |
| Is unnecessary abstraction avoided? | Three ports, two state machines, no dependencies beyond std. |

## Layout

```text
.aikit/guidelines.md  binding project rules G-001..G-028
tasks.txt             built-in task briefs
src/lib.rs            crate root and module list
src/core.rs           pure probe/finish decisions, Failure, EventDraft
src/state.rs          round + blind state machines
src/needs.rs          NEED protocol parser
src/harness.rs        function inventory, contracts and conformance gate
src/bench.rs          median, arms, before/after verdicts, article renderer
src/analyze.rs        audit-log analysis, AI-review parsing and rendering
src/json.rs           pure JSON string helpers
src/prompt.rs         protocol-aware / blind / AI-review prompts (pure)
src/answer.rs         pure extraction of a structured answer
src/defaults.rs       local endpoint/model/task/timeout defaults
src/tasks.rs          concrete task briefs (built in + --tasks)
src/tools.rs          deterministic CALL|<name>|<arg> tool protocol
src/verify.rs         pure verifier for generated functions vs task samples
src/judge.rs          pluggable judges (file/process/stdin)
src/quality.rs        shell-side "every named function has a test" gate
src/revision.rs       shell-side source/git revision fingerprint (G-021)
src/http.rs           real HTTP ModelAdapter (Ollama / OpenAI-compatible)
src/model.rs          ModelAdapter seam + scripted adapter
src/ports.rs          sink / synthesizer seams
src/round.rs          imperative shell for protocol-aware rounds
src/events.rs         append-only fsynced JSONL log
src/wait.rs           bounded child-process wait (no pipe deadlock)
src/main.rs           CLI edge and command dispatch
src/bin/compile_check.rs  compiles recovered function inventories
tests/all.rs          consolidated integration-test entry point
tests/suite/          architecture, integration, HTTP, analyze, tools and
                      generated cycle-benchmark tests
tests/support/        judge, bridge, mock/local model-server fixtures
analysis/matrix.py    reproducible scaffold/capability 2x2 scoring
analysis/test_matrix.py  its unit tests
```

## Autonomous waves

`autopilot` tags each wave with a per-session suffix, so a `cycle1` in one
session cannot leak stale token or speed metrics into another. It stops early
and logs `autopilot_stagnant` when two consecutive waves repeat the same
judge verdict, reason and capability set: an unchanged review is not progress.
Strict `NEED` validation rejects declarations with empty fields, a missing
signature or a copied placeholder; such lines are reported as malformed and
no longer count as protocol adherence. The article's wave trend reports
distinct capabilities and only scores actually emitted by a judge.
`lab/waves.md` is the append-only journal of these improvements: each wave
records its goal, change and the measurements taken at the time.

## Reproducible scoring

`python analysis/matrix.py` recomputes the scaffold/capability 2x2 from
`lab/events.jsonl`: one score per task per cell using each task's latest logged
outcome, counting only `model_done` (plain cells) or `model_tool_call`
(scaffold cells) completions, with `verifier_fallback` never counted. Scaffold
cells are reported two ways: *strict*, where the completing call's arguments
came from the worker (`arg_source=model`), and *routed*, where the harness
filled a missing argument from the task's own contract (`arg_source=task`).
The script also prints 95% Wilson intervals and, with `--table`, the per-task
table body used by the accompanying article. Run it from the repository root;
pass `--events` to score a different audit log.

## Compile check

`cargo run --bin compile_check -- --dir lab [--write lab/generated_functions.rs]
[--verify tasks.txt]` recovers the declared functions from `lab/events.jsonl`,
withholds stubs and placeholders, renders the inventory as Rust module source
and compiles it with `rustc --emit metadata` under a bounded wait. With
`--verify`, it also builds and runs a small verifier that calls each recovered
function with the sample arguments in the task brief and asserts the expected
result (`compile-check: ok: add(2, 3) = 5`). The main harness applies the same
conformance gate before a function enters the inventory and logs
`capability_withheld` with the concrete reason when a declaration has no
executable contract.

## Local defaults

`autopilot`, `sweep`, `multi` and `blind` default to the running local model
at `http://127.0.0.1:8250/v1/chat/completions` (`--api openai`, `--models llama`;
the task defaults to `sum-pair`). `autopilot` defaults to the conversation
bridge judge: **the AI agent speaking with the operator is the judge** on every
cold start (see `AGENTS.md`). Do not replace the judge with a support script in
a real run; pass `--judge-file`, `--judge-command` or `--analyzer-model` to
override. So a full autonomous wave is simply:

```bash
cargo run -- autopilot --dir lab --cycles 2
```

Every flag still overrides its default.

## Judge role at cold start (G-028)

The review brief already tells the receiving agent that it is the AI judge, not the worker, that it must answer over the conversation bridge with a single `{"type":"review","text":"..."}` line, and that a new capability should be declared as a full executable contract `NEED|name|fn(args) -> ret|<rust body>|why`. A 2-field `NEED|name|why` asks the harness to recover a built-in contract. No human needs to tell an agent it is the judge after a cold start: the role and the reply shape travel with the brief. Judge instructions are added to `build_cold_start_review` and G-028, not to a one-off session prompt.
