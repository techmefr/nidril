use nidril_core::outbound::{apply, deploy_outcome, plan, signature_matches, to_model, Apply};

#[test]
fn a_dead_endpoint_does_not_stop_a_deploy_and_a_wrong_signature_is_seen() {
    assert_eq!(
        deploy_outcome(true, false),
        (true, Some("the endpoint was not reached"))
    );
    assert_eq!(deploy_outcome(true, true), (true, None));
    assert!(signature_matches("abc", "abc"));
    for bad in ["abd", "ab", ""] {
        assert!(!signature_matches("abc", bad));
    }
}

#[test]
fn reading_a_plan_changes_nothing_and_an_outside_change_stops_the_apply() {
    let current = vec!["web".to_string()];
    let wanted = vec!["db".to_string()];
    assert_eq!(plan(&current, &wanted), ["+db", "-web"]);
    assert_eq!(current, ["web"]);
    assert_eq!(
        apply(
            &current,
            &["web".to_string(), "manual".to_string()],
            &wanted
        ),
        Apply::Drifted
    );
    assert!(matches!(
        apply(&current, &current, &wanted),
        Apply::Change(_)
    ));
}

#[test]
fn switching_the_assistant_off_sends_nothing_and_no_secret_leaves() {
    assert_eq!(to_model(false, true, "log", &[]), None);
    assert_eq!(to_model(true, false, "log", &[]), None);
    assert_eq!(
        to_model(true, true, "key canary-2", &["canary-2"]).as_deref(),
        Some("key [hidden]")
    );
    assert!(deploy_outcome(true, false).0);
}
