//! Extensions, runtime changes, leadership and what a person may run.

/// Refused: built for another version, or asking for more than it is allowed.
pub fn may_enable(api: u32, host_api: u32, asked: &[&str], allowed: &[&str]) -> bool {
    api == host_api && asked.iter().all(|a| allowed.contains(a))
}

/// Disabling only switches off; what it stored is left as it was.
pub fn disable(enabled: &mut bool, state: &[u8]) -> Vec<u8> {
    *enabled = false;
    state.to_vec()
}

/// What a runtime offers, and what a workload needs that it lacks.
pub fn compatibility(needs: &[&str], offers: &[&str]) -> Vec<String> {
    needs
        .iter()
        .filter(|n| !offers.contains(n))
        .map(|n| n.to_string())
        .collect()
}

/// A change of runtime is proposed only with its report, never made silently.
pub fn propose(
    needs: &[&str],
    current: &str,
    target: &str,
    offers: &[&str],
) -> (String, Vec<String>) {
    let missing = compatibility(needs, offers);
    let chosen = if missing.is_empty() { target } else { current };
    (chosen.to_string(), missing)
}

/// One leader per term: a vote is given once.
#[derive(Debug, Default)]
pub struct Election {
    term: u64,
    leader: Option<String>,
}

impl Election {
    pub fn claim(&mut self, node: &str, term: u64) -> bool {
        if term > self.term {
            self.term = term;
            self.leader = None;
        }
        if term == self.term && self.leader.is_none() {
            self.leader = Some(node.into());
        }
        term == self.term && self.leader.as_deref() == Some(node)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Applied,
    NotApplied,
    Unknown,
}

/// What a new leader does with the job the old one had: look, never run twice.
pub fn takeover(observed: Option<bool>) -> Outcome {
    match observed {
        Some(true) => Outcome::Applied,
        Some(false) => Outcome::NotApplied,
        None => Outcome::Unknown,
    }
}

/// Only named diagnoses run, and each request is noted, refused or not.
pub fn diagnose(request: &str, journal: &mut Vec<String>) -> bool {
    let known = ["logs", "status", "ports", "disk"].contains(&request);
    journal.push(format!(
        "{request}: {}",
        if known { "run" } else { "refused" }
    ));
    known
}

/// A rollback says which release it brings back and what it cannot bring back.
pub fn rollback_notice(release: &str, digest: &str, may: bool) -> Option<String> {
    may.then(|| format!("back to {release} ({digest}); data written since is not undone"))
}
