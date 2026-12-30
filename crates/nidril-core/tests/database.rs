use nidril_core::database::{restore, upgrade, Refused, Restore};

#[test]
fn an_upgrade_needs_a_verified_backup_and_a_plan() {
    assert_eq!(upgrade(false, &["dump"]), Err(Refused::NoVerifiedBackup));
    assert_eq!(upgrade(true, &[]), Err(Refused::NoMigrationPlan));
    assert_eq!(upgrade(true, &["dump", "load"]), Ok(()));
}

#[test]
fn a_restore_overwrites_nothing_by_default_and_checks_destination_and_key() {
    let ask = |destination, key, overwrite| {
        let request = Restore {
            destination,
            key,
            overwrite,
        };
        restore(&request, &["shop"], "right")
    };
    assert_eq!(ask("shop-restored", "right", false), Ok(()));
    assert_eq!(ask("shop", "right", false), Err(Refused::WouldOverwrite));
    assert_eq!(ask("shop", "right", true), Ok(()));
    assert_eq!(ask("../etc", "right", true), Err(Refused::Destination));
    assert_eq!(ask("", "right", true), Err(Refused::Destination));
    assert_eq!(ask("other", "wrong", false), Err(Refused::Key));
}
