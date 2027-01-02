use nidril_core::job::IllegalTransition;
use std::fmt;

#[derive(Debug)]
pub enum StoreError {
    Database(rusqlite::Error),
    NewerSchema(i64),
    UnknownJob(i64),
    UnknownState(String),
    Illegal(IllegalTransition),
    TargetBusy(String),
    KeyReused(String),
    EmptyField,
    /// Which place has no room left, and its limit.
    OverQuota(String),
    /// A stored access rule that cannot be read back: nothing is assumed.
    UnreadableRule,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Database(e) => write!(f, "database error: {e}"),
            Self::NewerSchema(v) => write!(f, "store schema {v} is newer than this release"),
            Self::UnknownJob(id) => write!(f, "unknown job: {id}"),
            Self::UnknownState(s) => write!(f, "unreadable job state: {s}"),
            Self::Illegal(e) => e.fmt(f),
            Self::TargetBusy(t) => write!(f, "another job is active or in doubt on {t}"),
            Self::KeyReused(k) => write!(f, "idempotency key reused for another target: {k}"),
            Self::EmptyField => f.write_str("target and key must not be empty"),
            Self::OverQuota(place) => write!(f, "over the quota of {place}"),
            Self::UnreadableRule => f.write_str("unreadable access rule"),
        }
    }
}
impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Database(e)
    }
}

impl From<IllegalTransition> for StoreError {
    fn from(e: IllegalTransition) -> Self {
        Self::Illegal(e)
    }
}
