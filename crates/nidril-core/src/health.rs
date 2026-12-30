//! Backups and agent versions. What is not known to be good is not good.

#[derive(Clone, Debug)]
pub struct Backup {
    pub taken_at: u64,
    /// `None`: never verified.
    pub verified: Option<bool>,
    pub key_available: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Problem {
    Missing,
    TooOld,
    Corrupt,
    Unverified,
    NoKey,
}

/// An empty list is the only healthy answer.
pub fn backup_problems(latest: Option<&Backup>, now: u64, max_age: u64) -> Vec<Problem> {
    let Some(backup) = latest else {
        return vec![Problem::Missing];
    };
    let mut problems = Vec::new();
    if now.saturating_sub(backup.taken_at) > max_age {
        problems.push(Problem::TooOld);
    }
    match backup.verified {
        Some(true) => {}
        Some(false) => problems.push(Problem::Corrupt),
        None => problems.push(Problem::Unverified),
    }
    if !backup.key_available {
        problems.push(Problem::NoKey);
    }
    problems
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
}

/// Same major and at most one minor apart. Anything else may only be read.
pub fn may_change(controller: Version, agent: Version) -> bool {
    controller.major == agent.major && controller.minor.abs_diff(agent.minor) <= 1
}

/// An update never starts by itself on production.
pub fn may_update(production: bool, approved: bool) -> bool {
    !production || approved
}
