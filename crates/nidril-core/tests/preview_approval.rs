use nidril_core::{
    access::{Effect, Object, Rule, Scope, Verb},
    approval::{approve, Plan},
    promotion,
};

#[test]
fn a_changed_source_or_digest_voids_the_approval_and_nothing_is_promoted() {
    let rules = [Rule {
        principal: "bo".into(),
        effect: Effect::Allow,
        verb: Verb::Approve,
        scope: Scope {
            organisation: "home".into(),
            ..Scope::default()
        },
        not_before: None,
        expires_at: None,
    }];
    let plan = |source: &str, digest: &str| Plan {
        author: "ana".into(),
        target: Object {
            organisation: "home".into(),
            project: "blog".into(),
            environment: "preview".into(),
            host: "lab".into(),
            resource: "web".into(),
        },
        changes: vec![format!("source {source}"), format!("digest {digest}")],
    };
    let approval = approve(&rules, "bo", &plan("c1", "d1"), false, 0).unwrap();
    assert!(approval.covers(&plan("c1", "d1")));
    assert!(!approval.covers(&plan("c2", "d1")));
    assert!(!approval.covers(&plan("c1", "d2")));
    let production = promotion::Environment {
        name: "production".into(),
        settings: [("release".to_string(), "old".to_string())].into(),
    };
    let planned = promotion::plan("d1", &production);
    assert_eq!(planned.digest, "d1");
    assert_eq!(production.settings["release"], "old");
}
