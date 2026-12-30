//! What stands between an evaluation and a plan to activate it.

#[derive(Clone, Debug)]
pub struct Evaluation {
    pub succeeded: bool,
    /// Dependency and the revision it is locked to.
    pub inputs: Vec<(String, Option<String>)>,
    pub caches: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Blocker {
    Evaluation,
    Unlocked(String),
    Cache(String),
}

pub fn plan(evaluation: &Evaluation, trusted: &[&str]) -> Result<(), Vec<Blocker>> {
    let mut blockers = Vec::new();
    if !evaluation.succeeded {
        blockers.push(Blocker::Evaluation);
    }
    for (name, locked) in &evaluation.inputs {
        if locked.as_deref().is_none_or(str::is_empty) {
            blockers.push(Blocker::Unlocked(name.clone()));
        }
    }
    for cache in &evaluation.caches {
        if !trusted.contains(&cache.as_str()) {
            blockers.push(Blocker::Cache(cache.clone()));
        }
    }
    if blockers.is_empty() {
        Ok(())
    } else {
        Err(blockers)
    }
}
