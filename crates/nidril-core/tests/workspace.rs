use nidril_core::workspace::{may_open, view, Session, Target, Workload};

#[test]
fn an_operator_sees_their_workloads_with_secrets_masked_and_no_host() {
    let workload = |project: &str, name: &str| Workload {
        project: project.into(),
        name: name.into(),
        host: "secret-host".into(),
        variables: vec![
            ("TOKEN".into(), "canary".into(), true),
            ("PORT".into(), "80".into(), false),
        ],
    };
    let seen = view(&[workload("blog", "web"), workload("shop", "api")], "blog");
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].name, "web");
    let written = format!("{seen:?}");
    assert!(written.contains("80"));
    assert!(!written.contains("canary") && !written.contains("secret-host"));
}

#[test]
fn an_expired_or_revoked_session_closes_and_the_host_is_out_of_reach() {
    let session = |token_revoked| Session {
        expires_at: 100,
        token_revoked,
    };
    assert!(may_open(session(false), Target::Workload, 99));
    assert!(!may_open(session(false), Target::Workload, 100));
    assert!(!may_open(session(true), Target::Workload, 0));
    assert!(!may_open(session(false), Target::Host, 0));
}
