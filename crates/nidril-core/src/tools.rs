//! What an assistant may call. A text it reads never changes these answers.

use crate::access::{decide, Object, Rule, Verb};

#[derive(Clone, Debug)]
pub struct Tool {
    pub name: &'static str,
    pub verb: Verb,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    UnknownTool,
    Revoked,
    NeedsApproval,
    NotAllowed,
}

#[derive(Clone, Debug)]
pub struct Token<'a> {
    pub principal: &'a str,
    pub revoked: bool,
}

/// The decision takes the tool, the token, the target and a recorded approval.
/// No argument carries what a document or a log asked for.
pub fn call(
    catalogue: &[Tool],
    name: &str,
    token: &Token<'_>,
    rules: &[Rule],
    target: &Object,
    approved: bool,
    now: u64,
) -> Result<(), Refused> {
    let tool = catalogue
        .iter()
        .find(|t| t.name == name)
        .ok_or(Refused::UnknownTool)?;
    if token.revoked {
        return Err(Refused::Revoked);
    }
    if !decide(rules, token.principal, tool.verb, target, now) {
        return Err(Refused::NotAllowed);
    }
    if tool.verb != Verb::Read && !approved {
        return Err(Refused::NeedsApproval);
    }
    Ok(())
}
