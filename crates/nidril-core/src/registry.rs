//! A release pins a digest. Tags move; releases do not.

use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct Registry {
    tags: BTreeMap<String, String>,
    releases: BTreeMap<String, String>,
    pub log: Vec<String>,
}

impl Registry {
    pub fn push(&mut self, tag: &str, digest: &str) {
        self.tags.insert(tag.into(), digest.into());
    }

    /// Resolve the tag once. A release name is never written twice.
    pub fn release(&mut self, name: &str, tag: &str) -> Option<&str> {
        let digest = self.tags.get(tag)?.clone();
        Some(self.releases.entry(name.into()).or_insert(digest))
    }

    pub fn pinned(&self, name: &str) -> Option<&str> {
        self.releases.get(name).map(String::as_str)
    }

    /// The log says who failed, never what they offered.
    pub fn login(&mut self, user: &str, offered: &str, expected: &str) -> bool {
        let ok = offered == expected;
        if !ok {
            self.log.push(format!("login refused for {user}"));
        }
        ok
    }
}
