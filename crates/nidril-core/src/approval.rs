//! An approval is of one exact plan: change anything and it no longer counts.

use crate::access::{decide, Object, Rule, Verb};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    pub author: String,
    pub target: Object,
    /// What will be done, in order.
    pub changes: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Approval {
    pub approver: String,
    plan: Plan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    /// No rule lets this principal approve there.
    NotAllowed,
    /// Authors may not approve their own plans here.
    OwnPlan,
}

pub fn approve(
    rules: &[Rule],
    approver: &str,
    plan: &Plan,
    self_approval: bool,
    now: u64,
) -> Result<Approval, Refused> {
    if !decide(rules, approver, Verb::Approve, &plan.target, now) {
        return Err(Refused::NotAllowed);
    }
    if !self_approval && approver == plan.author {
        return Err(Refused::OwnPlan);
    }
    Ok(Approval {
        approver: approver.into(),
        plan: plan.clone(),
    })
}

impl Approval {
    pub fn covers(&self, plan: &Plan) -> bool {
        self.plan == *plan
    }
}
