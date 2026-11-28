//! Explicit state machine for a round's lifecycle.
//!
//! Phases are linear: Idle -> Probing -> Evolving -> Answering -> Logged.
//! Any live phase may fail; only Reset leaves Failed. The driver cannot
//! accidentally skip a phase because transitions are checked here.

/// Where a round currently is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Probing,
    Evolving,
    Answering,
    Logged,
    Failed(String),
}

/// What happened to trigger a transition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    Start,
    Probed,
    Evolved,
    Answered,
    Logged,
    Fail(String),
    Reset,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidTransition {
    pub from: Phase,
    pub signal: String,
}

/// Pure transition function — the single source of truth for legal ordering.
pub fn transition(phase: &Phase, signal: &Signal) -> Result<Phase, InvalidTransition> {
    let reject = || InvalidTransition {
        from: phase.clone(),
        signal: format!("{:?}", signal),
    };
    match (phase, signal) {
        (_, Signal::Reset) => Ok(Phase::Idle),
        (Phase::Failed(_), _) => Err(reject()),
        (_, Signal::Fail(message)) => Ok(Phase::Failed(message.clone())),
        (Phase::Idle, Signal::Start) => Ok(Phase::Probing),
        (Phase::Probing, Signal::Probed) => Ok(Phase::Evolving),
        (Phase::Evolving, Signal::Evolved) => Ok(Phase::Answering),
        (Phase::Answering, Signal::Answered) => Ok(Phase::Logged),
        (Phase::Logged, Signal::Logged) => Ok(Phase::Logged),
        _ => Err(reject()),
    }
}

/// Stateful wrapper used by the round driver; keeps a history for the log.
#[derive(Debug)]
pub struct RoundMachine {
    pub phase: Phase,
    pub history: Vec<Phase>,
}

impl Default for RoundMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl RoundMachine {
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle,
            history: vec![Phase::Idle],
        }
    }

    pub fn advance(&mut self, signal: Signal) -> Result<&Phase, InvalidTransition> {
        let next = transition(&self.phase, &signal)?;
        self.phase = next;
        self.history.push(self.phase.clone());
        Ok(&self.phase)
    }
}

/// Lifecycle of the blind condition: solve the work, then have AI judge it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlindPhase {
    Idle,
    Solved,
    Judged,
    Logged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlindSignal {
    Solved,
    Judged,
    Logged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlindError {
    pub from: BlindPhase,
    pub signal: String,
}

pub fn blind_transition(
    phase: &BlindPhase,
    signal: &BlindSignal,
) -> Result<BlindPhase, BlindError> {
    let reject = || BlindError {
        from: phase.clone(),
        signal: format!("{:?}", signal),
    };
    match (phase, signal) {
        (BlindPhase::Idle, BlindSignal::Solved) => Ok(BlindPhase::Solved),
        (BlindPhase::Solved, BlindSignal::Judged) => Ok(BlindPhase::Judged),
        (BlindPhase::Judged, BlindSignal::Logged) => Ok(BlindPhase::Logged),
        _ => Err(reject()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_visits_every_phase() {
        let mut m = RoundMachine::new();
        m.advance(Signal::Start).unwrap();
        m.advance(Signal::Probed).unwrap();
        m.advance(Signal::Evolved).unwrap();
        m.advance(Signal::Answered).unwrap();
        m.advance(Signal::Logged).unwrap();
        assert_eq!(m.phase, Phase::Logged);
        assert_eq!(m.history.len(), 6);
    }

    #[test]
    fn cannot_skip_a_phase() {
        let mut m = RoundMachine::new();
        assert!(m.advance(Signal::Answered).is_err());
        m.advance(Signal::Start).unwrap();
        assert_eq!(m.advance(Signal::Answered).unwrap_err().from, Phase::Probing);
        assert_eq!(m.phase, Phase::Probing);
    }

    #[test]
    fn blind_workflow_cannot_judge_before_an_answer() {
        assert!(blind_transition(&BlindPhase::Idle, &BlindSignal::Judged).is_err());
        let solved = blind_transition(&BlindPhase::Idle, &BlindSignal::Solved).unwrap();
        assert_eq!(solved, BlindPhase::Solved);
        let judged = blind_transition(&solved, &BlindSignal::Judged).unwrap();
        assert_eq!(
            blind_transition(&judged, &BlindSignal::Logged).unwrap(),
            BlindPhase::Logged
        );
        assert!(blind_transition(&judged, &BlindSignal::Judged).is_err());
    }

    #[test]
    fn failure_is_terminal_until_reset() {
        let mut m = RoundMachine::new();
        m.advance(Signal::Start).unwrap();
        m.advance(Signal::Fail("no response".into())).unwrap();
        assert!(matches!(m.phase, Phase::Failed(_)));
        assert!(m.advance(Signal::Probed).is_err());
        m.advance(Signal::Reset).unwrap();
        assert_eq!(m.phase, Phase::Idle);
    }
}
