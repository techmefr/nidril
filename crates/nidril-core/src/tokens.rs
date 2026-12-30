//! Access tokens. Only a fingerprint is kept, so nothing written down can give
//! the token back.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

fn mark(token: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    token.hash(&mut hasher);
    hasher.finish()
}

#[derive(Debug)]
struct Entry {
    owner: String,
    mark: u64,
    revoked: bool,
}

#[derive(Debug, Default)]
pub struct Tokens {
    entries: Vec<Entry>,
    history: Vec<String>,
}

impl Tokens {
    pub fn issue(&mut self, owner: &str, token: &str) {
        self.entries.push(Entry {
            owner: owner.into(),
            mark: mark(token),
            revoked: false,
        });
        self.history.push(format!("issued to {owner}"));
    }

    pub fn revoke(&mut self, owner: &str) {
        for entry in self.entries.iter_mut().filter(|e| e.owner == owner) {
            entry.revoked = true;
        }
        self.history.push(format!("revoked for {owner}"));
    }

    pub fn caller(&mut self, token: &str) -> Option<String> {
        let found = self
            .entries
            .iter()
            .find(|e| e.mark == mark(token) && !e.revoked)
            .map(|e| e.owner.clone());
        self.history.push(match &found {
            Some(owner) => format!("call by {owner}"),
            None => "call refused".into(),
        });
        found
    }

    pub fn history(&self) -> &[String] {
        &self.history
    }

    pub fn export(&self) -> Vec<(&str, bool)> {
        self.entries
            .iter()
            .map(|e| (e.owner.as_str(), e.revoked))
            .collect()
    }
}
