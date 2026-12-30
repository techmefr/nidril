//! Job lifecycle. Persistence, leases and locks belong to the orchestrator.

use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum JobState {
    Requested,
    Planned,
    AwaitingApproval,
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Unknown,
}

/// What an inspection of the real target showed for a job in doubt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Observation {
    Applied,
    NotApplied,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IllegalTransition {
    pub from: JobState,
    pub to: JobState,
}

impl fmt::Display for IllegalTransition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "illegal job transition: {:?} -> {:?}",
            self.from, self.to
        )
    }
}
impl std::error::Error for IllegalTransition {}

impl JobState {
    /// A normal step of the lifecycle. A job in doubt cannot leave `Unknown`
    /// this way: it must be reconciled.
    pub fn advance(self, to: Self) -> Result<Self, IllegalTransition> {
        use JobState::*;
        let allowed = match self {
            Requested => matches!(to, Planned | Failed | Cancelled),
            Planned => matches!(to, AwaitingApproval | Queued | Failed | Cancelled),
            AwaitingApproval => matches!(to, Queued | Failed | Cancelled),
            Queued => matches!(to, Running | Failed | Cancelled),
            Running => matches!(to, Succeeded | Failed | Cancelled | Unknown),
            Succeeded | Failed | Cancelled | Unknown => false,
        };
        if allowed {
            Ok(to)
        } else {
            Err(IllegalTransition { from: self, to })
        }
    }

    /// The worker disappeared. Work in flight is in doubt, never successful.
    pub fn worker_lost(self) -> Self {
        match self {
            Self::Running => Self::Unknown,
            other => other,
        }
    }

    /// Settle a job in doubt from what was observed on the target.
    pub fn reconcile(self, observed: Observation) -> Result<Self, IllegalTransition> {
        let to = match observed {
            Observation::Applied => Self::Succeeded,
            Observation::NotApplied => Self::Failed,
        };
        if self == Self::Unknown {
            Ok(to)
        } else {
            Err(IllegalTransition { from: self, to })
        }
    }

    /// Put a failed attempt back in the queue. Only the caller knows that
    /// trying again is safe.
    pub fn retry(self) -> Result<Self, IllegalTransition> {
        if self == Self::Running {
            Ok(Self::Queued)
        } else {
            Err(IllegalTransition {
                from: self,
                to: Self::Queued,
            })
        }
    }

    pub fn is_final(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}
