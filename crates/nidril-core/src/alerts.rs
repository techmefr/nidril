//! Say a problem once, remind rarely, say when it is over, and never hide that
//! the message did not leave.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Notice {
    Firing(String),
    Reminder(String),
    Recovered(String),
}

#[derive(Debug, Default)]
pub struct Alerts {
    /// When each ongoing problem was last announced.
    firing: BTreeMap<String, u64>,
    undelivered: BTreeSet<String>,
    every: u64,
}

impl Alerts {
    pub fn reminding_every(seconds: u64) -> Self {
        Self {
            every: seconds,
            ..Self::default()
        }
    }

    pub fn observe(&mut self, check: &str, healthy: bool, now: u64) -> Option<Notice> {
        if healthy {
            return self
                .firing
                .remove(check)
                .map(|_| Notice::Recovered(check.into()));
        }
        match self.firing.get(check) {
            Some(last) if now.saturating_sub(*last) < self.every => None,
            known => {
                let notice = match known {
                    Some(_) => Notice::Reminder(check.into()),
                    None => Notice::Firing(check.into()),
                };
                self.firing.insert(check.into(), now);
                Some(notice)
            }
        }
    }

    /// Record whether a destination took the last message.
    pub fn delivered(&mut self, destination: &str, taken: bool) {
        if taken {
            self.undelivered.remove(destination);
        } else {
            self.undelivered.insert(destination.into());
        }
    }

    pub fn broken_destinations(&self) -> Vec<&str> {
        self.undelivered.iter().map(String::as_str).collect()
    }
}
