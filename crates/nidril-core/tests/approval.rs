use nidril_core::{
    access::{Effect, Object, Rule, Scope, Verb},
    approval::{approve, Plan, Refused},
};

fn may_approve(principal: &str) -> Rule {
    Rule {
        principal: principal.into(),
        effect: Effect::Allow,
        verb: Verb::Approve,
        scope: Scope {
            organisation: "home".into(),
            ..Scope::default()
        },
        not_before: None,
        expires_at: Some(100),
    }
}

fn plan() -> Plan {
    Plan {
        author: "ana".into(),
        target: Object {
            organisation: "home".into(),
            project: "site".into(),
            environment: "production".into(),
            host: "lab".into(),
            resource: "blog".into(),
        },
        changes: vec!["rollback blog".into()],
    }
}

#[test]
fn changing_anything_in_the_plan_voids_the_approval() {
    let approval = approve(&[may_approve("bo")], "bo", &plan(), false, 0).unwrap();
    assert!(approval.covers(&plan()));
    let mut more = plan();
    more.changes.push("deploy blog".into());
    let mut elsewhere = plan();
    elsewhere.target.host = "other".into();
    let mut other = plan();
    other.changes = vec!["deploy blog".into()];
    let mut author = plan();
    author.author = "bo".into();
    for changed in [more, elsewhere, other, author] {
        assert!(!approval.covers(&changed), "{changed:?}");
    }
}

#[test]
fn an_author_cannot_approve_their_own_plan_when_it_is_forbidden() {
    let rules = [may_approve("ana")];
    assert_eq!(
        approve(&rules, "ana", &plan(), false, 0),
        Err(Refused::OwnPlan)
    );
    assert!(approve(&rules, "ana", &plan(), true, 0).is_ok());
}

#[test]
fn approving_takes_a_right_that_still_holds() {
    assert_eq!(
        approve(&[], "bo", &plan(), false, 0),
        Err(Refused::NotAllowed)
    );
    assert_eq!(
        approve(&[may_approve("bo")], "bo", &plan(), false, 100),
        Err(Refused::NotAllowed)
    );
}
