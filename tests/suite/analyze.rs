//! Regression tests for the review-verdict parser repaired in stage 3.

use harness_lab::analyze::verdict_from_review;

#[test]
fn explicit_verdict_lines_win() {
    assert_eq!(verdict_from_review("VERDICT|accept|solid answer").as_deref(), Some("accept"));
    assert_eq!(verdict_from_review("VERDICT|reject|echoed the task").as_deref(), Some("reject"));
}

#[test]
fn prose_verdicts_are_whole_tokens_only() {
    assert_eq!(verdict_from_review("I accept this answer.").as_deref(), Some("accept"));
    assert_eq!(verdict_from_review("This answer is unacceptable."), None);
    assert_eq!(verdict_from_review("I would revise the wording.").as_deref(), Some("revise"));
}

#[test]
fn negated_verdicts_are_not_verdicts() {
    assert_eq!(verdict_from_review("I cannot accept this answer."), None);
    assert_eq!(verdict_from_review("I can't accept this answer."), None);
    assert_eq!(verdict_from_review("We do not accept the claim."), None);
    assert_eq!(
        verdict_from_review("We reject the answer and do not accept the claim.").as_deref(),
        Some("reject")
    );
}