//! Domain types. No transport, shell execution or filesystem I/O here.

pub mod access;
pub mod activation;
pub mod alerts;
pub mod approval;
pub mod audit;
pub mod builders;
pub mod continuity;
pub mod database;
pub mod day;
pub mod detect;
pub mod environment_file;
pub mod extension;
pub mod governance;
pub mod graph;
pub mod health;
pub mod intake;
pub mod job;
pub mod leak;
pub mod limits;
pub mod manifest;
pub mod network;
pub mod outbound;
pub mod pipeline;
pub mod placement;
pub mod portability;
pub mod preview;
pub mod project;
pub mod promotion;
pub mod registry;
pub mod routes;
pub mod runs;
pub mod sandbox;
pub mod scaling;
pub mod schedule;
pub mod scope;
pub mod script;
pub mod session;
pub mod signals;
pub mod source;
pub mod teams;
pub mod template;
pub mod tenancy;
pub mod tokens;
pub mod tools;
pub mod transfer;
pub mod trust;
pub mod variables;
pub mod volumes;
pub mod workload;
pub mod workspace;

use std::{fmt, str::FromStr};

/// Full Git object ID; prevents ambiguous, mutable branch names and path traversal.
/// The ID labels a release; it is not proof of artifact provenance.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Revision(String);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InvalidRevision;

impl fmt::Display for InvalidRevision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected a full lowercase hexadecimal Git object ID (40 or 64 characters)")
    }
}
impl std::error::Error for InvalidRevision {}

impl FromStr for Revision {
    type Err = InvalidRevision;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if matches!(value.len(), 40 | 64)
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            Ok(Self(value.to_owned()))
        } else {
            Err(InvalidRevision)
        }
    }
}

impl Revision {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Revision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// Initial policy domain for a future authenticated controller. Local CLI
/// authorization is the OS identity and directory permissions, not this model.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    InventoryRead,
    StaticPlan,
    StaticDeploy,
    StaticRollback,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Grant {
    pub principal: String,
    pub project: String,
    pub host: String,
    pub action: Action,
}

/// Exact-scope grants; implicit default deny. Callers must supply an authenticated
/// principal from a future transport, never an identity claimed by a remote client.
pub fn permits(
    grants: &[Grant],
    principal: &str,
    project: &str,
    host: &str,
    action: Action,
) -> bool {
    !principal.is_empty()
        && !project.is_empty()
        && !host.is_empty()
        && grants.iter().any(|g| {
            g.principal == principal && g.project == project && g.host == host && g.action == action
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revision_is_exact() {
        assert!("a".repeat(40).parse::<Revision>().is_ok());
        assert!("9".repeat(64).parse::<Revision>().is_ok());
        for v in [
            "main",
            "../escape",
            "",
            "abc",
            &"G".repeat(40),
            &"A".repeat(40),
        ] {
            assert!(v.parse::<Revision>().is_err(), "{v}");
        }
    }

    #[test]
    fn unauthorized_scopes_are_denied() {
        let grants = [Grant {
            principal: "publisher".into(),
            project: "gcompi".into(),
            host: "lab".into(),
            action: Action::StaticDeploy,
        }];
        assert!(permits(
            &grants,
            "publisher",
            "gcompi",
            "lab",
            Action::StaticDeploy
        ));
        assert!(!permits(
            &grants,
            "publisher",
            "other",
            "lab",
            Action::StaticDeploy
        ));
        assert!(!permits(
            &grants,
            "publisher",
            "gcompi",
            "other",
            Action::StaticDeploy
        ));
        assert!(!permits(
            &grants,
            "publisher",
            "gcompi",
            "lab",
            Action::StaticRollback
        ));
        assert!(!permits(
            &grants,
            "reader",
            "gcompi",
            "lab",
            Action::StaticDeploy
        ));
        assert!(!permits(
            &[],
            "publisher",
            "gcompi",
            "lab",
            Action::StaticDeploy
        ));
    }
}
