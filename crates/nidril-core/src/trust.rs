//! What a job may rely on: live secrets, known artifacts, untouched
//! protections and declarations nobody changed behind our back.

use std::collections::{BTreeMap, BTreeSet};

/// A secret as the controller knows it: never its value.
#[derive(Clone, Debug)]
pub struct Secret {
    pub name: String,
    pub expires_at: Option<u64>,
    pub revoked: bool,
}

/// Why a job may not start. The message names the secret, nothing else.
pub fn unusable(needed: &[&str], known: &[Secret], now: u64) -> Option<String> {
    needed.iter().find_map(|name| {
        let why = match known.iter().find(|s| s.name == *name) {
            None => "is unknown",
            Some(s) if s.revoked => "is revoked",
            Some(s) if s.expires_at.is_some_and(|end| end <= now) => "has expired",
            Some(_) => return None,
        };
        Some(format!("secret {name} {why}"))
    })
}

#[derive(Clone, Debug)]
pub struct Exception {
    pub dependency: String,
    pub reason: String,
    pub approver: String,
    pub expires_at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Blocked {
    Digest,
    Dependency(String),
}

/// Let an artifact through, noting every exception it relied on.
pub fn gate(
    expected_digest: &str,
    digest: &str,
    dependencies: &[&str],
    forbidden: &[&str],
    exceptions: &[Exception],
    now: u64,
    audit: &mut Vec<String>,
) -> Result<(), Blocked> {
    if expected_digest != digest {
        return Err(Blocked::Digest);
    }
    let mut used = Vec::new();
    for dependency in dependencies.iter().filter(|d| forbidden.contains(d)) {
        let exception = exceptions
            .iter()
            .find(|e| {
                e.dependency == *dependency
                    && !e.reason.trim().is_empty()
                    && !e.approver.is_empty()
                    && now < e.expires_at
            })
            .ok_or_else(|| Blocked::Dependency(dependency.to_string()))?;
        used.push(format!(
            "{dependency} allowed by {}: {}",
            exception.approver, exception.reason
        ));
    }
    audit.extend(used);
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    OpenPort(u16),
    DisableBanning,
    WeakenSsh,
    Publish,
}

/// The changes to refuse. A forbidden one never passes, and an automatic
/// deployment touches no protection at all.
pub fn refused(changes: &[Change], allowed_ports: &[u16], automatic: bool) -> Vec<Change> {
    changes
        .iter()
        .copied()
        .filter(|change| match change {
            Change::Publish => false,
            Change::OpenPort(port) => automatic || !allowed_ports.contains(port),
            Change::DisableBanning | Change::WeakenSsh => true,
        })
        .collect()
}

/// Declared names whose observed digest is different or gone. Reported, never
/// overwritten.
pub fn drifted<'a>(
    declared: &'a BTreeMap<String, String>,
    observed: &BTreeMap<String, String>,
) -> Vec<&'a str> {
    declared
        .iter()
        .filter(|(name, digest)| observed.get(*name) != Some(*digest))
        .map(|(name, _)| name.as_str())
        .collect()
}

/// Generations that may be collected: not current, not kept for recovery, and
/// older than the `keep` newest.
pub fn collectable(
    generations: &[u64],
    current: u64,
    recovery: &BTreeSet<u64>,
    keep: usize,
) -> Vec<u64> {
    let mut newest = generations.to_vec();
    newest.sort_unstable_by(|a, b| b.cmp(a));
    newest
        .into_iter()
        .skip(keep)
        .filter(|g| *g != current && !recovery.contains(g))
        .collect()
}
