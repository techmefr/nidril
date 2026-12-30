use nidril_core::health::{backup_problems, may_change, may_update, Backup, Problem, Version};

#[test]
fn a_missing_old_corrupt_or_locked_backup_is_never_healthy() {
    let good = Backup {
        taken_at: 1000,
        verified: Some(true),
        key_available: true,
    };
    assert!(backup_problems(Some(&good), 1100, 200).is_empty());
    assert_eq!(backup_problems(None, 0, 200), [Problem::Missing]);
    assert_eq!(backup_problems(Some(&good), 2000, 200), [Problem::TooOld]);
    for (verified, key_available, expected) in [
        (Some(false), true, Problem::Corrupt),
        (None, true, Problem::Unverified),
        (Some(true), false, Problem::NoKey),
    ] {
        let bad = Backup {
            verified,
            key_available,
            ..good.clone()
        };
        assert_eq!(backup_problems(Some(&bad), 1100, 200), [expected]);
    }
}

#[test]
fn an_incompatible_agent_changes_nothing_and_production_is_not_updated_by_surprise() {
    let version = |major, minor| Version { major, minor };
    let controller = version(1, 4);
    for agent in [version(1, 3), version(1, 4), version(1, 5)] {
        assert!(may_change(controller, agent), "{agent:?}");
    }
    for agent in [version(1, 2), version(1, 6), version(2, 4), version(0, 4)] {
        assert!(!may_change(controller, agent), "{agent:?}");
    }
    assert!(!may_update(true, false));
    assert!(may_update(true, true));
    assert!(may_update(false, false));
}
