//! Only approved scripts, with typed arguments, inside the caller's rights.

use crate::access::{decide, Object, Rule, Verb};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum Parameter {
    Number { min: i64, max: i64 },
    Choice(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct Script {
    pub name: String,
    pub version: u32,
    pub approved: bool,
    pub parameters: BTreeMap<String, Parameter>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    Unknown,
    NotApproved,
    Argument(String),
    OutOfScope,
}

/// What may be started. Nothing else reaches an executor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Invocation {
    pub script: String,
    pub version: u32,
    pub arguments: BTreeMap<String, String>,
}

pub fn admit(
    catalogue: &[Script],
    name: &str,
    arguments: &BTreeMap<String, String>,
    rules: &[Rule],
    principal: &str,
    target: &Object,
    now: u64,
) -> Result<Invocation, Refused> {
    if !decide(rules, principal, Verb::Deploy, target, now) {
        return Err(Refused::OutOfScope);
    }
    let script = catalogue
        .iter()
        .find(|s| s.name == name)
        .ok_or(Refused::Unknown)?;
    if !script.approved {
        return Err(Refused::NotApproved);
    }
    if let Some(extra) = arguments
        .keys()
        .find(|k| !script.parameters.contains_key(*k))
    {
        return Err(Refused::Argument(extra.clone()));
    }
    for (name, parameter) in &script.parameters {
        let valid = arguments.get(name).is_some_and(|value| match parameter {
            Parameter::Number { min, max } => value
                .parse::<i64>()
                .is_ok_and(|n| n >= *min && n <= *max),
            Parameter::Choice(allowed) => allowed.contains(value),
        });
        if !valid {
            return Err(Refused::Argument(name.clone()));
        }
    }
    Ok(Invocation {
        script: script.name.clone(),
        version: script.version,
        arguments: arguments.clone(),
    })
}
