# Autopilot backlog -- cycle 1 (revise)

Judge reason: protocol followed in 4 of 5 rounds but the final answers are unreliable

Generated from the AI review of the session. Every item cites the logged evidence.

## Add capability

- formatter -- the final result needs a short labelled line

## Fix defect

- answer echoed the task -- reply with only the computed result
- max-of-two returned 8 instead of 7 -- compute the larger of the two inputs

## Strengths

- bounded rounds all finished -- no context overflow was observed

## Risks

- n_ctx 1024 context pressure -- shorten the replayed transcript

## Evidence

- task_step.raw

