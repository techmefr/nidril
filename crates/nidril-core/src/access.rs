//! Authorization: default deny, and a matching denial always wins. The caller
//! supplies an authenticated principal and the current time.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Allow,
    Deny,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verb {
    Read,
    ReadSecret,
    Plan,
    Deploy,
    Rollback,
    Approve,
    Grant,
}

/// The one thing an operation acts on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Object {
    pub organisation: String,
    pub project: String,
    pub environment: String,
    pub host: String,
    pub resource: String,
}

/// A set of objects inside one organisation; `None` means any.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Scope {
    pub organisation: String,
    pub project: Option<String>,
    pub environment: Option<String>,
    pub host: Option<String>,
    pub resource: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rule {
    pub principal: String,
    pub effect: Effect,
    pub verb: Verb,
    pub scope: Scope,
    pub not_before: Option<u64>,
    pub expires_at: Option<u64>,
}

impl Scope {
    fn fields(&self) -> [&Option<String>; 4] {
        [&self.project, &self.environment, &self.host, &self.resource]
    }

    fn contains(&self, object: &Object) -> bool {
        let actual = [
            &object.project,
            &object.environment,
            &object.host,
            &object.resource,
        ];
        self.organisation == object.organisation
            && self
                .fields()
                .iter()
                .zip(actual)
                .all(|(wanted, actual)| wanted.as_ref().is_none_or(|w| w == actual))
    }

    fn covers(&self, other: &Self) -> bool {
        self.organisation == other.organisation
            && self
                .fields()
                .iter()
                .zip(other.fields())
                .all(|(mine, theirs)| mine.is_none() || *mine == theirs)
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.organisation == other.organisation
            && self
                .fields()
                .iter()
                .zip(other.fields())
                .all(|(mine, theirs)| mine.is_none() || theirs.is_none() || *mine == theirs)
    }
}

impl Rule {
    fn active(&self, now: u64) -> bool {
        self.not_before.is_none_or(|start| now >= start)
            && self.expires_at.is_none_or(|end| now < end)
    }
}

pub fn decide(rules: &[Rule], principal: &str, verb: Verb, object: &Object, now: u64) -> bool {
    let mut allowed = false;
    for rule in rules.iter().filter(|r| {
        r.principal == principal && r.verb == verb && r.active(now) && r.scope.contains(object)
    }) {
        match rule.effect {
            Effect::Deny => return false,
            Effect::Allow => allowed = true,
        }
    }
    allowed && !principal.is_empty()
}

/// Nobody widens their own rights, and nobody hands out more than they hold:
/// the same verb, on a covered scope, for no longer than their own.
pub fn may_add(rules: &[Rule], granter: &str, new: &Rule, now: u64) -> bool {
    if granter.is_empty() || (new.principal == granter && new.effect == Effect::Allow) {
        return false;
    }
    let holds = |verb: Verb| {
        let mine = || {
            rules
                .iter()
                .filter(move |r| r.principal == granter && r.verb == verb && r.active(now))
        };
        // A denial still to come counts too, if the new right would reach it.
        let denied = rules.iter().any(|r| {
            r.principal == granter
                && r.verb == verb
                && r.effect == Effect::Deny
                && r.scope.overlaps(&new.scope)
                && r.expires_at.is_none_or(|end| now < end)
                && r.not_before
                    .is_none_or(|start| new.expires_at.is_none_or(|end| start < end))
        });
        !denied
            && mine().any(|r| {
                r.effect == Effect::Allow
                    && r.scope.covers(&new.scope)
                    && r.expires_at
                        .is_none_or(|end| new.expires_at.is_some_and(|theirs| theirs <= end))
            })
    };
    holds(Verb::Grant) && (new.effect == Effect::Deny || holds(new.verb))
}
