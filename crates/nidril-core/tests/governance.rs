use nidril_core::governance::{
    audit_of, contrast, default_modules, has_access, over_quota, release_allowed, works_offline,
    Module,
};
use std::collections::BTreeMap;

#[test]
fn a_removed_group_member_loses_access_and_a_passed_quota_is_only_shown() {
    let mut groups = BTreeMap::from([("ops".to_string(), ["ana".to_string()].into())]);
    assert!(has_access(&groups, "ops", "ana"));
    groups.get_mut("ops").unwrap().remove("ana");
    assert!(!has_access(&groups, "ops", "ana"));
    let used = BTreeMap::from([("cpu".to_string(), 3), ("disk".to_string(), 1)]);
    let quota = BTreeMap::from([("cpu".to_string(), 2), ("disk".to_string(), 5)]);
    assert_eq!(over_quota(&used, &quota), ["cpu"]);
    assert_eq!(used["cpu"], 3);
}

#[test]
fn a_theme_keeps_contrast_and_an_audit_export_stays_in_its_organisation() {
    let dark = [17, 16, 25];
    assert!(contrast([245, 244, 250], dark) >= 4.5);
    assert!(contrast([179, 176, 194], dark) >= 4.5);
    assert!(contrast([33, 29, 48], [244, 243, 248]) >= 4.5);
    assert!(contrast([60, 60, 70], dark) < 4.5);
    assert_eq!(audit_of(&[("a", "x"), ("b", "y")], "a"), ["x"]);
}

#[test]
fn a_critical_failure_on_any_frontier_stops_the_release() {
    let mut results = BTreeMap::from([
        ("api", true),
        ("agent", true),
        ("build", true),
        ("ui", true),
    ]);
    assert!(release_allowed(&results));
    results.insert("build", false);
    assert!(!release_allowed(&results));
    results.remove("build");
    assert!(!release_allowed(&results));
}

#[test]
fn cutting_the_internet_keeps_local_work_going() {
    assert!(works_offline(&[], &[]));
    assert!(works_offline(&["git"], &["git"]));
    assert!(!works_offline(&["telemetry"], &["git"]));
}

#[test]
fn no_payment_module_or_outside_account_is_on_by_default() {
    let module = |name: &str, payment, external_account| Module {
        name: name.into(),
        payment,
        external_account,
    };
    let all = [
        module("core", false, false),
        module("billing", true, false),
        module("hosted", false, true),
    ];
    assert_eq!(default_modules(&all), ["core"]);
}
