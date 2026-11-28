# Autopilot cycle 1 -- revise

## Method

Each round shows a task brief and the current harness inventory to a model, records the functions it declares, synthesizes those functions, then asks for its answer. Probe, evolve, answer and total milliseconds are measured by the shell and appended to an audit log. Benchmarks below are derived from that log, not from a second run.

Tasks used: sum-pair, uppercase, long-report

## Results

| Model | Rounds | Functions added | Mean ms | Median ms | Min ms | Max ms |
|---|---:|---:|---:|---:|---:|---:|
| llama-adopt-r144 (after) | 2 | 1 | 3780 | 3780 | 2527 | 5033 |
| llama-adopt-r144 (before) | 2 | 0 | 1444 | 1444 | 1287 | 1602 |

- llama-adopt-r144 before -> after on [sum-pair, uppercase]: capability +1, speed 1444ms -> 3780ms (x0.38), **Adopt** -- capability gained
  - keep: capability +1, speed x0.38, success +0; revert: capability -1, speed x2.62, success -0

## Harness evolution

Functions ever requested (1): add

Shared across models: 

## AI review of blind responses

- conversation conv-203008-1795826174803-judge | subject llama-adopt-r144 | judge self | verdict Some("revise") | score Some(5) | confidence Some(75)
  - ADD add -- the task requires summing two integers
  - EVIDENCE task_step.raw
- conversation conv-203008-1795826196941-judge | subject llama-adopt-r144 | judge self | verdict Some("accept") | score Some(7) | confidence Some(80)
  - ADD format_result -- report should be labelled
  - EVIDENCE autopilot_cycle.prompt_tokens
- conversation conv-207608-1795826822931-judge | subject llama-adopt-r144 | judge self | verdict Some("revise") | score Some(5) | confidence Some(75)
  - ADD add -- the task requires summing two integers
  - EVIDENCE task_step.raw
- conversation conv-223504-1795827017065-judge | subject llama-adopt-r144 | judge self | verdict Some("revise") | score Some(5) | confidence Some(75)
  - ADD add -- the task requires summing two integers
  - EVIDENCE task_step.raw
- conversation conv-17140-1795843718226-judge | subject llama-adopt-r144 | judge self | verdict Some("revise") | score Some(5) | confidence Some(75)
  - ADD add -- the task requires summing two integers
  - EVIDENCE task_step.raw
- conversation conv-12564-1795843955668-judge | subject llama-adopt-r144 | judge self | verdict Some("accept") | score Some(8) | confidence Some(0)
  - ADD formatter -- report should be formatted
- conversation conv-18324-1795844050346-judge | subject llama-adopt-r144 | judge self | verdict Some("accept") | score Some(8) | confidence Some(0)
  - ADD formatter -- report should be formatted
- conversation conv-12616-1795845767635-judge | subject llama-adopt-r144 | judge bridge | verdict Some("revise") | score Some(6) | confidence Some(75)
  - ADD formatter -- label the final result
  - DEFECT [major] echoed task -> expected give final answer
  - EVIDENCE task_step.raw
- conversation conv-2028-1795846854162-judge | subject llama-adopt-r144 | judge bridge | verdict Some("revise") | score Some(6) | confidence Some(75)
  - ADD formatter -- label the final result
  - DEFECT [major] echoed task -> expected give final answer
  - EVIDENCE task_step.raw
- conversation conv-13216-1795847282601-judge | subject llama-adopt-r144 | judge bridge | verdict Some("revise") | score Some(6) | confidence Some(75)
  - ADD formatter -- label the final result
  - DEFECT [major] echoed task -> expected give final answer
  - EVIDENCE task_step.raw
- conversation conv-3424-1795847508769-judge | subject llama-adopt-r144 | judge bridge | verdict Some("revise") | score Some(6) | confidence Some(75)
  - ADD formatter -- label the final result
  - DEFECT [major] echoed task -> expected give final answer
  - EVIDENCE task_step.raw
- conversation conv-6716-1795848354406-judge | subject llama-adopt-r144 | judge bridge | verdict Some("revise") | score Some(6) | confidence Some(75)
  - ADD formatter -- label the final result
  - DEFECT [major] echoed task -> expected give final answer
  - EVIDENCE task_step.raw
- conversation conv-4628-1795848607933-judge | subject llama-adopt-r144 | judge bridge | verdict Some("revise") | score Some(6) | confidence Some(75)
  - ADD formatter -- label the final result
  - DEFECT [major] echoed task -> expected give final answer
  - EVIDENCE task_step.raw
- conversation conv-16876-1795848813353-judge | subject llama-adopt-r144 | judge bridge | verdict Some("revise") | score Some(6) | confidence Some(75)
  - ADD formatter -- label the final result
  - DEFECT [major] echoed task -> expected give final answer
  - EVIDENCE task_step.raw
- conversation conv-2196-1795848940154-judge | subject llama-adopt-r144 | judge bridge | verdict Some("revise") | score Some(6) | confidence Some(75)
  - ADD formatter -- label the final result
  - DEFECT [major] echoed task -> expected give final answer
  - EVIDENCE task_step.raw
- conversation conv-3724-1795849334010-judge | subject llama-adopt-r144 | judge bridge | verdict Some("revise") | score Some(6) | confidence Some(75)
  - ADD formatter -- label the final result
  - DEFECT [major] echoed task -> expected give final answer
  - EVIDENCE task_step.raw
- conversation conv-22492-1795851304859-judge | subject llama-adopt-r144 | judge bridge | verdict Some("revise") | score Some(6) | confidence Some(75)
  - ADD formatter -- label the final result
  - DEFECT [major] echoed task -> expected give final answer
  - EVIDENCE task_step.raw

## Findings

- round 1 (llama-adopt-r144 / sum-pair): 1 malformed NEED line(s): NEED
- round 2 (llama-adopt-r144 / uppercase): 1 malformed NEED line(s): NEED|fn(a: i64, b: i64) -> i64|a + b|add two integers
- round 4 (llama-adopt-r144 / uppercase): agent ignored the NEED protocol -- no declaration lines in its raw response
- slowest round: 4 at 5033ms (llama-adopt-r144 / uppercase)

Reproduce with `harness-lab demo --dir <lab> --model <name>`, then `harness-lab benchmark --dir <lab>` and `harness-lab article --dir <lab> --out article.md`.
