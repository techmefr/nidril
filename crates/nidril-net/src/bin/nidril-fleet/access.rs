//! The fleet as its administrator sees it, and the rights on it. Whoever may
//! read the controller's files is trusted: `--as` states who is asking so the
//! rules apply and the request is recorded, it does not prove it.

use crate::Outcome;
use nidril_core::access::{Effect, Rule, Scope, Verb};
use nidril_net::{Caller, Controller, Place};
use nidril_store::Store;
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Longer than a long poll and its retry.
const ONLINE_SECONDS: u64 = 90;

fn open(dir: &Path) -> Result<Controller, Box<dyn std::error::Error>> {
    Ok(Controller::new(Store::open(&dir.join("state.db"))?))
}

fn now() -> Result<u64, Box<dyn std::error::Error>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

pub fn agents(dir: &Path) -> Outcome {
    let now = now()?;
    for seen in open(dir)?.agents()? {
        let age = now.saturating_sub(seen.seen_at);
        let state = if age <= ONLINE_SECONDS {
            "online"
        } else {
            "offline"
        };
        let report = seen.inventory.lines().collect::<Vec<_>>().join(" ");
        println!("{} {state} seen={age}s {report}", seen.agent);
    }
    Ok(())
}

pub fn place(dir: &Path, agent: &str, organisation: &str, project: &str, env: &str) -> Outcome {
    let place = Place {
        organisation: organisation.into(),
        project: project.into(),
        environment: env.into(),
    };
    Ok(open(dir)?.place(agent, place)?)
}

pub fn protect(dir: &Path, organisation: &str, env: &str, protected: bool) -> Outcome {
    Ok(open(dir)?.protect(organisation, env, protected)?)
}

fn verb(word: &str) -> Result<Verb, String> {
    Ok(match word {
        "read" => Verb::Read,
        "read-secret" => Verb::ReadSecret,
        "plan" => Verb::Plan,
        "deploy" => Verb::Deploy,
        "rollback" => Verb::Rollback,
        "approve" => Verb::Approve,
        "grant" => Verb::Grant,
        other => return Err(format!("unknown verb: {other}")),
    })
}

/// `scope` is organisation, project, environment, host, resource; `-` is any.
pub fn rule(dir: &Path, principal: &str, effect: &str, what: &str, scope: &[&str]) -> Outcome {
    let effect = match effect {
        "allow" => Effect::Allow,
        "deny" => Effect::Deny,
        other => return Err(format!("allow or deny, not {other}").into()),
    };
    let part = |i: usize| {
        scope
            .get(i)
            .filter(|word| **word != "-")
            .map(|word| word.to_string())
    };
    let organisation = part(0).ok_or("a rule names its organisation")?;
    if scope.len() > 5 {
        return Err("a scope has at most five parts".into());
    }
    let rule = Rule {
        principal: principal.into(),
        effect,
        verb: verb(what)?,
        scope: Scope {
            organisation,
            project: part(1),
            environment: part(2),
            host: part(3),
            resource: part(4),
        },
        not_before: None,
        expires_at: None,
    };
    Ok(open(dir)?.add_rule(&rule)?)
}

pub fn submit_as(dir: &Path, principal: &str, agent: &str, key: &str, action: &str) -> Outcome {
    let caller = Caller {
        principal,
        now: now()?,
    };
    println!("{}", open(dir)?.submit_as(caller, agent, key, action)?);
    Ok(())
}
