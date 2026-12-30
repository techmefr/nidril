//! Which variables a service receives. Secrets are only ever references here.

use std::{collections::BTreeMap, fmt};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Scope {
    Global,
    Project(String),
    Environment {
        project: String,
        environment: String,
    },
    Service {
        project: String,
        environment: String,
        service: String,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Build,
    Runtime,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Value {
    Plain(String),
    SecretRef(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Variable {
    pub name: String,
    pub phase: Phase,
    pub scope: Scope,
    pub value: Value,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Target {
    pub project: String,
    pub environment: String,
    pub service: String,
}

/// A resolved variable and the scope that won, so the rule can be shown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Resolved {
    pub value: Value,
    pub from: Scope,
}

/// Two definitions of one name at the same level: refused rather than guessed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Conflict {
    pub name: String,
}

impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "variable defined twice at one level: {}", self.name)
    }
}
impl std::error::Error for Conflict {}

impl Scope {
    /// How specific this scope is for the target, or `None` if it does not apply.
    fn rank(&self, target: &Target) -> Option<u8> {
        match self {
            Self::Global => Some(0),
            Self::Project(project) => (*project == target.project).then_some(1),
            Self::Environment {
                project,
                environment,
            } => (*project == target.project && *environment == target.environment).then_some(2),
            Self::Service {
                project,
                environment,
                service,
            } => (*project == target.project
                && *environment == target.environment
                && *service == target.service)
                .then_some(3),
        }
    }
}

/// The most specific applicable definition of each name wins.
pub fn resolve(
    variables: &[Variable],
    target: &Target,
    phase: Phase,
) -> Result<BTreeMap<String, Resolved>, Conflict> {
    let mut best: BTreeMap<&str, (u8, bool, &Variable)> = BTreeMap::new();
    for variable in variables.iter().filter(|v| v.phase == phase) {
        let Some(rank) = variable.scope.rank(target) else {
            continue;
        };
        let entry = best
            .entry(&variable.name)
            .or_insert((rank, false, variable));
        if rank > entry.0 {
            *entry = (rank, false, variable);
        } else if rank == entry.0 && !std::ptr::eq(entry.2, variable) {
            entry.1 = true;
        }
    }
    best.into_iter()
        .map(|(name, (_, twice, variable))| {
            if twice {
                return Err(Conflict { name: name.into() });
            }
            let resolved = Resolved {
                value: variable.value.clone(),
                from: variable.scope.clone(),
            };
            Ok((name.into(), resolved))
        })
        .collect()
}
