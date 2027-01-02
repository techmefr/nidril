use nidril_core::access::{decide, Effect, Object, Rule, Scope, Verb};
use nidril_core::teams::{expand, is_team, may_give, may_join, may_leave, Member};

const NOW: u64 = 100;

fn rule(principal: &str, effect: Effect, verb: Verb, project: Option<&str>) -> Rule {
    Rule {
        principal: principal.into(),
        effect,
        verb,
        scope: Scope {
            organisation: "home".into(),
            project: project.map(Into::into),
            ..Scope::default()
        },
        not_before: None,
        expires_at: None,
    }
}

fn allow(principal: &str, verb: Verb) -> Rule {
    rule(principal, Effect::Allow, verb, None)
}

fn member(principal: &str) -> Member {
    Member {
        organisation: "home".into(),
        team: "web".into(),
        principal: principal.into(),
    }
}

fn may(rules: &[Rule], members: &[Member], principal: &str, organisation: &str) -> bool {
    let object = Object {
        organisation: organisation.into(),
        project: "shop".into(),
        environment: "production".into(),
        host: "web-1".into(),
        resource: "shop".into(),
    };
    let rules = expand(rules, members);
    decide(&rules, principal, Verb::Deploy, &object, NOW)
}

/// `ana` gives and deploys in the whole organisation.
fn governed() -> Vec<Rule> {
    vec![
        allow("ana", Verb::Grant),
        allow("ana", Verb::Deploy),
        allow("@web", Verb::Deploy),
    ]
}

#[test]
fn a_member_has_the_rights_of_the_team_and_loses_them_with_it() {
    let rules = governed();
    assert!(may(&rules, &[member("bob")], "bob", "home"));
    assert!(!may(&rules, &[], "bob", "home"));
    assert!(!may(&rules, &[member("bob")], "eve", "home"));
    assert!(!may(&rules, &[member("bob")], "bob", "elsewhere"));
    let namesake = Member {
        organisation: "elsewhere".into(),
        ..member("bob")
    };
    assert!(!may(&rules, &[namesake], "bob", "home"));
}

#[test]
fn being_called_like_a_team_gives_nothing() {
    assert!(!may(&governed(), &[member("bob")], "@web", "home"));
}

#[test]
fn what_a_team_is_denied_wins_over_what_a_member_is_allowed() {
    let mut rules = vec![allow("bob", Verb::Deploy)];
    rules.push(rule("@web", Effect::Deny, Verb::Deploy, None));
    assert!(!may(&rules, &[member("bob")], "bob", "home"));
}

#[test]
fn nobody_widens_their_own_team_nor_joins_one_by_themselves() {
    let rules = governed();
    let new = allow("@web", Verb::Deploy);
    assert!(may_give(&rules, &[], "ana", &new, NOW));
    assert!(!may_give(&rules, &[member("ana")], "ana", &new, NOW));
    assert!(!may_join(&rules, &[], "ana", &member("ana"), NOW));
    assert!(may_join(&rules, &[], "ana", &member("bob"), NOW));
}

#[test]
fn nobody_makes_a_member_of_a_team_that_holds_more_than_they_do() {
    let mut rules = governed();
    rules.push(allow("@web", Verb::Approve));
    assert!(!may_join(&rules, &[], "ana", &member("bob"), NOW));
    rules.last_mut().unwrap().expires_at = Some(NOW);
    assert!(may_join(&rules, &[], "ana", &member("bob"), NOW));
}

#[test]
fn a_part_of_an_organisation_does_not_decide_who_is_in_its_teams() {
    // Nothing is given to the team yet: what comes later would reach them.
    let rules = vec![
        rule("pat", Effect::Allow, Verb::Grant, Some("shop")),
        rule("pat", Effect::Allow, Verb::Deploy, Some("shop")),
    ];
    assert!(!may_join(&rules, &[], "pat", &member("bob"), NOW));
    assert!(!may_join(&[], &[], "pat", &member("bob"), NOW));
}

#[test]
fn leaving_a_team_never_lifts_a_denial_one_could_not_lift() {
    let mut rules = governed();
    let members = [member("bob"), member("ana")];
    assert!(may_leave(&rules, &members, "ana", &member("bob"), NOW));
    assert!(!may_leave(&rules, &members, "bob", &member("bob"), NOW));
    rules.push(rule("@web", Effect::Deny, Verb::Approve, None));
    assert!(!may_leave(&rules, &members, "ana", &member("bob"), NOW));
    assert!(!may_leave(&rules, &members, "ana", &member("ana"), NOW));
}

#[test]
fn a_team_is_named_in_plain_letters() {
    for good in ["web", "web-2"] {
        assert!(is_team(good), "{good}");
    }
    for bad in ["", "@web", "Web", "2web", "a b", "a/b", &"a".repeat(41)] {
        assert!(!is_team(bad), "{bad}");
    }
}
