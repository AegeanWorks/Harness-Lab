# Project Guidelines

Subordinate to AIKit principles (PRINCIPLE-000 R6, PRINCIPLE-001 R4). Add as '- **G-NNN** (source): rule'; IDs never reused. Detail: docs/guidelines-detail.md.

## Rules
- **G-001** (user): Pure core/state/needs/json/prompt/harness/bench/analyze.rs: no fs/env/proc/net/clock; architecture.rs.
- **G-002** (user): Edges: round/http=model,clock,registry,evidence; main=files/CLI; core plain-in/EventDraft-out.
- **G-003** (user): state.rs: round Idle->Probing->Evolving->Answering->Logged(+Failed/Reset); blind/long own; illegal typed+tested.
- **G-004** (user): Failure::{Adapter,Decision}->round_failed(failure_kind,phase,reason); never ad-hoc/swallow.
- **G-005** (user): Append-only/call: prompt/raw/tokens?,model_call_ms; success|none/round; task_completed|incomplete; tool_calls/success; bench rates; never rewrite/truncate—add kind.
- **G-006** (user): From log (load_registry): same-lab models inherit prior inventory; never reset.
- **G-007** (user): Cross: same tasks+separate conversations else Incomparable; VERDICT evidence-only, never hand-written; success_rate drop->Reject(G-022).
- **G-008** (user): Failing-first test; green cargo test. Pure I/O; e2e tests/suite/integration|http; architecture.rs.
- **G-009** (user): ModelAdapter/EvidenceSink/FunctionSynthesizer, not core; stdlib-only; deps approved.
- **G-010** (user): No anvil dep; copied patterns; never import/use projects/anvil.
- **G-011** (user): Only projects/harness-lab; never touch others' parent uncommitted work.
- **G-012** (user): Allocation-free reads (value_slice); seq from tail no rescan; sorted>linear; ms tests.
- **G-013** (user): Same tasks: --tag before/log -> edit -> --tag after/log -> benchmark; speed/tokens both legs else no claim.
- **G-014** (user): Conversation per model+phase (sweep/model); task=1 conversation across turns. Never mix/split.
- **G-015** (user): Blind: task-only, no harness/inventory/NEED; VERDICT/SCORE/CONFIDENCE/NEED/DROP/EDIT/DEFECT/STRENGTH/RISK/EVIDENCE review add/remove/edit/fix+evidence; log raw+parsed; cite.
- **G-016** (user): Faster committed, capability-same=Adopt (speed-first); unchanged/uncommitted=warmup (NoChange/Uncommitted), no improvement.
- **G-017** (user): No-live-model fixtures: test-new --dir<lab> --name<case>[--steps N]; test-run/test-multi. help=CLI guide; run first/maintain.
- **G-018** (user): Long: 1 prompt/conversation to DONE|<summary>; multi task_step; edit after task_completed(+ai_analysis); else task_incomplete.
- **G-019** (user): ASK|<q> -> task_question/answer, same conversation; --answers/--answer-model/bridge StdioAgentAnswerer (judge default); self manual-only.
- **G-020** (user): No NEED=finding≠zero (check_protocol: had_need_lines/declared_none/malformed). Bound replay; prompt/parser per G-013.
- **G-021** (user): Both in git; current()=<fp>:<HEAD>:<clean|dirty>; no-repo/dirty/same=no verdict; explicit commit pre-after+log id.
- **G-022** (user): Keep+revert: capability/speed both ways; capability-first, speed tiebreak. Never one-sided.
- **G-023** (user): Minimise tokens/context: prompt/completion/total+%/call; bounded/short/no-replay; reply_chars=150 tunable; turns short-user+reply only. Budget diagnostic not gate: trim/spend+why.
- **G-024** (user): Autonomy: autopilot (AI q&a/judge, bounded apply, before/after remeasure, commits, repeat); self manual-only. Judge=bridge StdioAgentJudge; --judge-file/command alt. Reject->autopilot_rejected blocks capability.
- **G-025** (user): Only lab/: append events.jsonl; git/llama/http subdirs. No root lab-*; tags/revisions/conversations distinguish.
- **G-027** (user): No untested src/ fn (tests/ or #[cfg(test)], same commit); check-tests red blocks; bench tests exempt none.
- **G-028** (user): Cold-start brief describes judge: speaking-AI not worker, protocol+5-field NEED, bridge reply. No reminder; updates brief+here. Scripts/files=fixtures, not real-run judge.
