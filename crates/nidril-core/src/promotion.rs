//! Moving one built release between environments, and what going back undoes.

use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Environment {
    pub name: String,
    pub settings: BTreeMap<String, String>,
}

/// A promotion of an exact digest into an environment as it was when planned.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Promotion {
    pub digest: String,
    target: Environment,
}

pub fn plan(digest: &str, target: &Environment) -> Promotion {
    Promotion {
        digest: digest.into(),
        target: target.clone(),
    }
}

impl Promotion {
    /// False once the environment changed: a new plan is needed.
    pub fn still_fits(&self, target: &Environment) -> bool {
        self.target == *target
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Migration {
    pub name: String,
    pub destructive: bool,
}

/// What a rollback brings back, and what it does not.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rollback {
    pub release: String,
    /// Volumes and databases stay as they are now.
    pub data_left_as_is: Vec<String>,
}

pub fn rollback(release: &str, data: &[String]) -> Rollback {
    Rollback {
        release: release.into(),
        data_left_as_is: data.to_vec(),
    }
}

/// The destructive migrations nobody has acknowledged yet. None may start
/// while there is one.
pub fn unannounced<'a>(migrations: &'a [Migration], acknowledged: &[String]) -> Vec<&'a str> {
    migrations
        .iter()
        .filter(|m| m.destructive && !acknowledged.contains(&m.name))
        .map(|m| m.name.as_str())
        .collect()
}
