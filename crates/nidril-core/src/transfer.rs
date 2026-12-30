//! Moving from another system, or copying: nothing is switched or deleted on
//! trust.

use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    pub supported: Vec<String>,
    /// Named, never silently dropped.
    pub unsupported: Vec<String>,
}

pub fn plan(found: &[&str], supported: &[&str]) -> Plan {
    let (yes, no): (Vec<&str>, Vec<&str>) =
        found.iter().copied().partition(|f| supported.contains(f));
    Plan {
        supported: yes.iter().map(|s| s.to_string()).collect(),
        unsupported: no.iter().map(|s| s.to_string()).collect(),
    }
}

/// What a sync has already received, so that a retry only sends the rest.
#[derive(Debug, Default)]
pub struct Sync {
    received: BTreeSet<String>,
}

impl Sync {
    pub fn received(&mut self, item: &str) {
        self.received.insert(item.into());
    }

    pub fn left<'a>(&self, items: &[&'a str]) -> Vec<&'a str> {
        items
            .iter()
            .copied()
            .filter(|item| !self.received.contains(*item))
            .collect()
    }
}

/// The source may be switched over only when what arrived is what left, and
/// works.
pub fn may_switch(sent: &str, received: &str, healthy: bool) -> bool {
    !sent.is_empty() && sent == received && healthy
}

/// Deleting the source is its own request: a switch never implies it.
pub fn may_delete_source(switched: bool, asked: bool) -> bool {
    switched && asked
}
