# Decisions

Why this project is built the way it is, oldest first. One entry per decision that changes a
contract, a dependency, a data format or the architecture; IDs are consecutive and never reused.

<!-- Entry format:
### ADR-NNN: <decision in one line>
- **Date**: YYYY-MM-DD
- **Status**: Accepted
- **Context**: <what forced the decision>
- **Decision**: <what was decided>
- **Consequences**: <what follows, including what it costs>
-->

### ADR-001: Generated bench timing asserts use best of five passes
- **Date**: 2026-12-11
- **Status**: Accepted
- **Context**: Full cargo test on the unmodified tree fails randomly in generated autopilot_cycle bench tests: the ms < 1000 wall-clock assert around a trivial check_protocol loop recorded 3191ms once, with a different bench test failing on each of three runs (108, 219, 220, 84), while each passes standalone - the stall is process scheduling, not protocol work.
- **Decision**: Generated benchmark tests run the protocol loop five times and assert the best elapsed pass is under 1000ms (same threshold, same work per pass); the generator template in src/main.rs and all 246 existing generated files use the new shape.
- **Consequences**: A consistently slow check_protocol still fails every repetition and stays red; a one-off scheduling stall no longer flakes the suite. This changes the measurement method of a generated timing assert, not its threshold or the capability assertions beside it.
