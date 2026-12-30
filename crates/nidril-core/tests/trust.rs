use nidril_core::trust::{
    collectable, drifted, gate, refused, unusable, Blocked, Change, Exception, Secret,
};
use std::collections::BTreeMap;

#[test]
fn an_expired_or_revoked_secret_blocks_the_job_without_telling_its_value() {
    let secret = |name: &str, expires_at, revoked| Secret {
        name: name.into(),
        expires_at,
        revoked,
    };
    let known = [
        secret("live", Some(100), false),
        secret("old", Some(10), false),
        secret("gone", None, true),
    ];
    assert_eq!(unusable(&["live"], &known, 50), None);
    for (name, message) in [
        ("old", "secret old has expired"),
        ("gone", "secret gone is revoked"),
        ("none", "secret none is unknown"),
    ] {
        assert_eq!(
            unusable(&["live", name], &known, 50),
            Some(message.to_string())
        );
    }
}

#[test]
fn a_forged_artifact_is_blocked_and_an_exception_is_motivated_audited_and_ends() {
    let exception = |reason: &str| Exception {
        dependency: "left-pad".into(),
        reason: reason.into(),
        approver: "ana".into(),
        expires_at: 100,
    };
    let mut audit = Vec::new();
    let mut check = |digest: &str, exceptions: &[Exception], now| {
        gate(
            "abc",
            digest,
            &["serde", "left-pad"],
            &["left-pad"],
            exceptions,
            now,
            &mut audit,
        )
    };
    let blocked = Err(Blocked::Dependency("left-pad".into()));
    let good = [exception("until the next release")];
    assert_eq!(check("abd", &good, 0), Err(Blocked::Digest));
    assert_eq!(check("abc", &[], 0), blocked);
    assert_eq!(check("abc", &[exception("  ")], 0), blocked);
    assert_eq!(check("abc", &good, 0), Ok(()));
    assert_eq!(check("abc", &good, 100), blocked);
    assert_eq!(audit, ["left-pad allowed by ana: until the next release"]);
}

#[test]
fn a_forbidden_rule_is_refused_and_autodeploy_touches_no_protection() {
    let plan = [
        Change::Publish,
        Change::OpenPort(443),
        Change::OpenPort(5432),
        Change::DisableBanning,
        Change::WeakenSsh,
    ];
    assert_eq!(
        refused(&plan, &[443], false),
        [
            Change::OpenPort(5432),
            Change::DisableBanning,
            Change::WeakenSsh
        ]
    );
    assert_eq!(refused(&plan, &[443], true), plan[1..]);
}

#[test]
fn an_outside_change_is_reported_and_a_recovery_generation_is_kept() {
    let map = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    let declared = map(&[("nginx", "a"), ("ssh", "b"), ("cron", "c")]);
    let observed = map(&[("nginx", "a"), ("ssh", "edited")]);
    let before = declared.clone();
    assert_eq!(drifted(&declared, &observed), ["cron", "ssh"]);
    assert_eq!(declared, before);
    let recovery = [2].into();
    assert_eq!(collectable(&[1, 2, 3, 4, 5], 3, &recovery, 1), [4, 1]);
}
