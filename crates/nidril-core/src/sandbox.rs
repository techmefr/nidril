//! Short lived workloads. Their end is written down, not remembered by a worker.

use crate::access::{decide, Object, Rule, Verb};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Workload {
    pub name: String,
    /// `None`: a permanent workload, never stopped from here.
    pub ends_at: Option<u64>,
}

/// What to stop, from the records alone, so a restarted worker finds it too.
pub fn overdue(workloads: &[Workload], now: u64) -> Vec<&str> {
    workloads
        .iter()
        .filter(|w| w.ends_at.is_some_and(|end| end <= now))
        .map(|w| w.name.as_str())
        .collect()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    NotAllowed,
    Ended,
    Permanent,
}

/// Keeping a sandbox longer takes a right that holds now.
pub fn extend(
    workload: &mut Workload,
    until: u64,
    rules: &[Rule],
    principal: &str,
    object: &Object,
    now: u64,
) -> Result<(), Refused> {
    if !decide(rules, principal, Verb::Deploy, object, now) {
        return Err(Refused::NotAllowed);
    }
    let end = workload.ends_at.ok_or(Refused::Permanent)?;
    if end <= now {
        return Err(Refused::Ended);
    }
    workload.ends_at = Some(until.max(end));
    Ok(())
}
