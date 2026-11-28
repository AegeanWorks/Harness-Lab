# Autopilot backlog -- cycle 1 (revise)

Judge reason: one labelled answer appeared but arithmetic is still unstable

Generated from the AI review of the session. Every item cites the logged evidence.

## Add capability

- formatter -- keep the labelled final line

## Fix defect

- answer echoed the task -- reply with only the computed result
- max-of-two returned 8 instead of 7 -- compute the larger of the two inputs

## Strengths

- bounded context -- no overflow observed

## Risks

- n_ctx 1024 context pressure -- shorten the replayed transcript

## Evidence

- task_step.raw

