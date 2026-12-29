use nidril_core::access::{decide, may_add, Effect, Object, Rule, Scope, Verb};

fn object(environment: &str) -> Object {
    Object {
        organisation: "home".into(),
        project: "gcompi".into(),
        environment: environment.into(),
        host: "lab".into(),
        resource: "cms".into(),
    }
}

fn scope(environment: Option<&str>) -> Scope {
    Scope {
        organisation: "home".into(),
        environment: environment.map(Into::into),
        ..Scope::default()
    }
}

fn rule(principal: &str, effect: Effect, verb: Verb, environment: Option<&str>) -> Rule {
    Rule {
        principal: principal.into(),
        effect,
        verb,
        scope: scope(environment),
        not_before: None,
        expires_at: None,
    }
}

fn allow(principal: &str, verb: Verb, environment: Option<&str>) -> Rule {
    rule(principal, Effect::Allow, verb, environment)
}

#[test]
fn a_staging_developer_reads_nothing_of_production() {
    let rules = [
        allow("dev", Verb::Read, Some("staging")),
        allow("dev", Verb::ReadSecret, Some("staging")),
    ];
    for verb in [Verb::Read, Verb::ReadSecret] {
        assert!(decide(&rules, "dev", verb, &object("staging"), 0));
        assert!(!decide(&rules, "dev", verb, &object("prod"), 0));
    }
    assert!(!decide(&rules, "dev", Verb::Deploy, &object("staging"), 0));
    assert!(!decide(&[], "dev", Verb::Read, &object("staging"), 0));
}

#[test]
fn a_denial_wins_over_any_allowance() {
    let rules = [
        allow("ops", Verb::Deploy, None),
        rule("ops", Effect::Deny, Verb::Deploy, Some("prod")),
    ];
    assert!(decide(&rules, "ops", Verb::Deploy, &object("staging"), 0));
    assert!(!decide(&rules, "ops", Verb::Deploy, &object("prod"), 0));
}

#[test]
fn rules_apply_only_inside_their_time_window() {
    let mut temporary = allow("ops", Verb::Deploy, None);
    temporary.not_before = Some(10);
    temporary.expires_at = Some(20);
    let rules = [temporary];
    for (now, expected) in [(9, false), (10, true), (19, true), (20, false)] {
        let got = decide(&rules, "ops", Verb::Deploy, &object("prod"), now);
        assert_eq!(got, expected, "at {now}");
    }
}

#[test]
fn nobody_raises_their_own_rights_or_exceeds_them() {
    let rules = [
        allow("lead", Verb::Grant, Some("staging")),
        allow("lead", Verb::Deploy, Some("staging")),
    ];
    let staging = allow("dev", Verb::Deploy, Some("staging"));
    assert!(may_add(&rules, "lead", &staging, 0));
    for refused in [
        allow("lead", Verb::Deploy, Some("staging")),
        allow("dev", Verb::Deploy, Some("prod")),
        allow("dev", Verb::Deploy, None),
        allow("dev", Verb::ReadSecret, Some("staging")),
    ] {
        assert!(!may_add(&rules, "lead", &refused, 0), "{refused:?}");
    }
    assert!(!may_add(&rules, "dev", &staging, 0));
}

#[test]
fn a_delegation_cannot_outlive_the_right_it_comes_from() {
    let mut grant = allow("lead", Verb::Grant, None);
    grant.expires_at = Some(100);
    let rules = [grant, allow("lead", Verb::Deploy, None)];
    let mut new = allow("dev", Verb::Deploy, None);
    assert!(!may_add(&rules, "lead", &new, 0));
    new.expires_at = Some(101);
    assert!(!may_add(&rules, "lead", &new, 0));
    new.expires_at = Some(100);
    assert!(may_add(&rules, "lead", &new, 0));
}

#[test]
fn a_delegation_cannot_outlast_a_denial_already_scheduled() {
    let mut later = rule("lead", Effect::Deny, Verb::Deploy, None);
    later.not_before = Some(100);
    let rules = [
        allow("lead", Verb::Grant, None),
        allow("lead", Verb::Deploy, None),
        later,
    ];
    let mut new = allow("dev", Verb::Deploy, None);
    assert!(!may_add(&rules, "lead", &new, 0));
    new.expires_at = Some(101);
    assert!(!may_add(&rules, "lead", &new, 0));
    new.expires_at = Some(100);
    assert!(may_add(&rules, "lead", &new, 0));
}
