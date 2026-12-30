use nidril_core::{
    access::{Effect, Object, Rule, Scope, Verb},
    sandbox::{extend, overdue, Refused, Workload},
};

fn workload(name: &str, ends_at: Option<u64>) -> Workload {
    Workload {
        name: name.into(),
        ends_at,
    }
}

#[test]
fn an_expired_sandbox_is_found_again_and_permanent_work_is_left_alone() {
    let stored = [
        workload("database", None),
        workload("try-1", Some(100)),
        workload("try-2", Some(300)),
    ];
    assert_eq!(overdue(&stored, 100), ["try-1"]);
    assert_eq!(overdue(&stored, 1000), ["try-1", "try-2"]);
}

#[test]
fn extending_takes_a_right_that_still_holds() {
    let rules = [Rule {
        principal: "ana".into(),
        effect: Effect::Allow,
        verb: Verb::Deploy,
        scope: Scope {
            organisation: "home".into(),
            ..Scope::default()
        },
        not_before: None,
        expires_at: Some(150),
    }];
    let object = Object {
        organisation: "home".into(),
        project: "lab".into(),
        environment: "sandbox".into(),
        host: "lab".into(),
        resource: "try-1".into(),
    };
    let mut sandbox = workload("try-1", Some(200));
    let ask = |sandbox: &mut Workload, who: &str, now| {
        extend(sandbox, 400, &rules, who, &object, now)
    };
    assert_eq!(ask(&mut sandbox, "bo", 100), Err(Refused::NotAllowed));
    assert_eq!(ask(&mut sandbox, "ana", 150), Err(Refused::NotAllowed));
    assert_eq!(ask(&mut sandbox, "ana", 100), Ok(()));
    assert_eq!(sandbox.ends_at, Some(400));
    let mut ended = workload("try-0", Some(50));
    assert_eq!(ask(&mut ended, "ana", 100), Err(Refused::Ended));
}
