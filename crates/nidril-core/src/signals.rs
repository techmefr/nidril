//! Telemetry and restores: nothing lost or broken goes unsaid.

use std::collections::{BTreeMap, VecDeque};

/// A bounded queue: a dead exporter never blocks the caller, it drops and says so.
pub struct Outbox {
    lines: VecDeque<String>,
    room: usize,
    pub dropped: u64,
}

impl Outbox {
    pub fn new(room: usize) -> Self {
        Self {
            lines: VecDeque::new(),
            room,
            dropped: 0,
        }
    }

    pub fn push(&mut self, line: &str) {
        if self.lines.len() == self.room {
            self.lines.pop_front();
            self.dropped += 1;
        }
        self.lines.push_back(line.into());
    }

    /// What is kept, headed by the loss if there was one.
    pub fn read(&self) -> Vec<String> {
        let loss = (self.dropped > 0).then(|| format!("[{} lines lost]", self.dropped));
        loss.into_iter().chain(self.lines.iter().cloned()).collect()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Step {
    pub trace: String,
    pub stage: &'static str,
    pub detail: String,
}

/// Every stage of one job under one trace ID, with the given values removed.
pub fn trace(id: &str, stages: &[(&'static str, &str)], secrets: &[&str]) -> Vec<Step> {
    stages
        .iter()
        .map(|(stage, detail)| Step {
            trace: id.into(),
            stage,
            detail: secrets
                .iter()
                .filter(|s| !s.is_empty())
                .fold(detail.to_string(), |d, s| d.replace(s, "[hidden]")),
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Restored {
    Valid,
    /// Taken while the data was moving: never declared good.
    Inconsistent,
    Differs,
}

/// Compare checksums by name after a restore.
pub fn verify_restore(
    consistent: bool,
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> Restored {
    if !consistent {
        Restored::Inconsistent
    } else if before.is_empty() || before != after {
        Restored::Differs
    } else {
        Restored::Valid
    }
}
