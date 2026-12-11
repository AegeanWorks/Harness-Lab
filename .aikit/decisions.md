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

### ADR-002: Delivery gates use one test harness, bounded waits and terse binding rules
- **Date**: 2026-12-11
- **Status**: Accepted
- **Context**: `aikit check harness-lab` failed on pre-existing debt: 254 top-level test binaries, four try_wait+sleep polling loops, an oversized 10,702-char guidelines file, README without the cold-start sections, two Python stub handlers, a UTF-8 BOM and no test profile. The flake fix could not be delivered while the gate stayed red.
- **Decision**: Move every integration test under `tests/suite/` with one `tests/all.rs` target and let autopilot write new generated benches into `tests/suite/` and register their module. Replace the polling loops with `src/wait.rs::wait_with_output_bounded`, which drains output in a waiter thread, waits with `recv_timeout`, and kills the process tree on timeout. Keep `.aikit/guidelines.md` under the 4,000-char binding limit and move the original wording to `docs/guidelines-detail.md`. Add the required README cold-start sections, implement `log_message` instead of `pass`, strip the BOM, and add the standard dev/test profiles.
- **Consequences**: `cargo test` builds one integration binary (296 tests) instead of 254; a hung judge, git read or rustc is killed on timeout rather than polled; agents read terse rules and can open the detail companion. The one-time suite compile is slower than a single generated test, but every later cycle reuses it, and the generated per-cycle filter still runs only the new test.