//! Several people given the same rights at once. A rule written for `@web` is for
//! the members of the team `web` of the organisation the rule is about.

use crate::access::{may_add, Effect, Rule, Scope, Verb};

const MARK: char = '@';
const LONGEST: usize = 40;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Member {
    pub organisation: String,
    pub team: String,
    pub principal: String,
}

/// The team a rule is written for, if it is for one.
pub fn team_of(principal: &str) -> Option<&str> {
    principal.strip_prefix(MARK)
}

pub fn is_team(name: &str) -> bool {
    name.len() <= LONGEST
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Member {
    fn is_under(&self, rule: &Rule) -> bool {
        team_of(&rule.principal) == Some(&self.team) && rule.scope.organisation == self.organisation
    }

    fn given(&self, rule: &Rule) -> Rule {
        Rule {
            principal: self.principal.clone(),
            ..rule.clone()
        }
    }
}

/// The rules as each person has them. None is left in the name of a team, so that
/// nobody gets its rights by being called like one.
pub fn expand(rules: &[Rule], members: &[Member]) -> Vec<Rule> {
    let mut all = Vec::with_capacity(rules.len());
    for rule in rules {
        if team_of(&rule.principal).is_none() {
            all.push(rule.clone());
            continue;
        }
        all.extend(
            members
                .iter()
                .filter(|member| member.is_under(rule))
                .map(|member| member.given(rule)),
        );
    }
    all
}

/// As [`may_add`], and nobody widens the team they are in.
pub fn may_give(rules: &[Rule], members: &[Member], granter: &str, new: &Rule, now: u64) -> bool {
    let is_own = members
        .iter()
        .any(|member| member.principal == granter && member.is_under(new));
    !(is_own && new.effect == Effect::Allow) && may_add(&expand(rules, members), granter, new, now)
}

/// Who is in a team is decided by who may give rights in its whole organisation:
/// what the team will be given later reaches every member.
pub fn governs(
    rules: &[Rule],
    members: &[Member],
    granter: &str,
    organisation: &str,
    now: u64,
) -> bool {
    let over_all = Rule {
        principal: String::new(),
        effect: Effect::Deny,
        verb: Verb::Read,
        scope: Scope {
            organisation: organisation.into(),
            ..Scope::default()
        },
        not_before: None,
        expires_at: None,
    };
    may_add(&expand(rules, members), granter, &over_all, now)
}

fn held<'a>(rules: &'a [Rule], member: &'a Member, now: u64) -> impl Iterator<Item = Rule> + 'a {
    rules
        .iter()
        .filter(move |rule| member.is_under(rule) && rule.expires_at.is_none_or(|end| now < end))
        .map(|rule| member.given(rule))
}

/// Joining is being given every right of the team at once: never oneself, and never
/// more than the one who decides holds.
pub fn may_join(rules: &[Rule], members: &[Member], granter: &str, new: &Member, now: u64) -> bool {
    let all = expand(rules, members);
    new.principal != granter
        && governs(rules, members, granter, &new.organisation, now)
        && held(rules, new, now).all(|rule| may_add(&all, granter, &rule, now))
}

/// Leaving lifts what the team is denied: it takes the right to allow it.
pub fn may_leave(
    rules: &[Rule],
    members: &[Member],
    granter: &str,
    gone: &Member,
    now: u64,
) -> bool {
    let left: Vec<Member> = members.iter().filter(|m| *m != gone).cloned().collect();
    let all = expand(rules, &left);
    governs(rules, &left, granter, &gone.organisation, now)
        && held(rules, gone, now).all(|rule| {
            let effect = match rule.effect {
                Effect::Allow => Effect::Deny,
                Effect::Deny => Effect::Allow,
            };
            may_add(&all, granter, &Rule { effect, ..rule }, now)
        })
}
