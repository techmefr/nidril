//! Who belongs where, and what leaving takes away.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default)]
pub struct Tenants {
    members: BTreeMap<String, BTreeSet<String>>,
    sessions: BTreeMap<String, BTreeSet<String>>,
}

impl Tenants {
    pub fn invite(&mut self, tenant: &str, email: &str) {
        self.members
            .entry(tenant.into())
            .or_default()
            .insert(email.into());
    }

    /// Membership is per tenant: the same address elsewhere gives nothing here.
    pub fn may_enter(&self, tenant: &str, email: &str) -> bool {
        self.members
            .get(tenant)
            .is_some_and(|members| members.contains(email))
    }

    pub fn sign_in(&mut self, tenant: &str, email: &str, session: &str) -> bool {
        let allowed = self.may_enter(tenant, email);
        if allowed {
            self.sessions
                .entry(format!("{tenant}/{email}"))
                .or_default()
                .insert(session.into());
        }
        allowed
    }

    /// Removing someone closes their sessions with it.
    pub fn remove(&mut self, tenant: &str, email: &str) {
        if let Some(members) = self.members.get_mut(tenant) {
            members.remove(email);
        }
        self.sessions.remove(&format!("{tenant}/{email}"));
    }

    pub fn holds(&self, tenant: &str, email: &str, session: &str) -> bool {
        self.sessions
            .get(&format!("{tenant}/{email}"))
            .is_some_and(|open| open.contains(session))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    Public,
    SignedIn,
}

/// A route is public only when it says so; otherwise the session needs the
/// route's scope.
pub fn may_reach(access: Access, scope: &str, held: Option<&[&str]>) -> bool {
    access == Access::Public || held.is_some_and(|scopes| scopes.contains(&scope))
}
