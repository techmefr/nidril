use nidril_core::continuity::{
    compatibility, diagnose, disable, may_enable, propose, rollback_notice, takeover, Election,
    Outcome,
};

#[test]
fn an_incompatible_or_greedy_extension_is_refused_and_disabling_keeps_state() {
    assert!(may_enable(1, 1, &["read"], &["read"]));
    assert!(!may_enable(2, 1, &["read"], &["read"]));
    assert!(!may_enable(1, 1, &["root"], &["read"]));
    let mut enabled = true;
    assert_eq!(disable(&mut enabled, b"state"), b"state");
    assert!(!enabled);
}

#[test]
fn a_runtime_change_comes_with_its_report_and_is_never_silent() {
    assert_eq!(compatibility(&["gpu", "volume"], &["volume"]), ["gpu"]);
    let (chosen, missing) = propose(&["gpu"], "docker", "wasm", &["volume"]);
    assert_eq!(
        (chosen.as_str(), missing),
        ("docker", vec!["gpu".to_string()])
    );
    assert_eq!(propose(&[], "docker", "podman", &[]).0, "podman");
}

#[test]
fn losing_the_leader_gives_one_new_leader_and_an_honest_result() {
    let mut election = Election::default();
    assert!(election.claim("a", 1));
    assert!(election.claim("b", 2));
    assert!(!election.claim("c", 2));
    assert!(!election.claim("a", 1));
    assert_eq!(takeover(Some(true)), Outcome::Applied);
    assert_eq!(takeover(Some(false)), Outcome::NotApplied);
    assert_eq!(takeover(None), Outcome::Unknown);
}

#[test]
fn an_arbitrary_command_is_refused_and_every_request_is_kept() {
    let mut journal = Vec::new();
    assert!(diagnose("logs", &mut journal));
    assert!(!diagnose("sh -c 'id'", &mut journal));
    assert_eq!(journal, ["logs: run", "sh -c 'id': refused"]);
}

#[test]
fn a_rollback_names_the_release_and_the_data_limit_or_says_nothing_without_the_right() {
    let notice = rollback_notice("r1", "sha256:a", true).unwrap();
    assert!(notice.contains("r1") && notice.contains("sha256:a") && notice.contains("data"));
    assert_eq!(rollback_notice("r1", "sha256:a", false), None);
}
