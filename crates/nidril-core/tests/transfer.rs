use nidril_core::transfer::{may_delete_source, may_switch, plan, Sync};

#[test]
fn what_cannot_be_moved_is_listed() {
    let plan = plan(&["service", "volume", "swarm"], &["service", "volume"]);
    assert_eq!(plan.supported, ["service", "volume"]);
    assert_eq!(plan.unsupported, ["swarm"]);
}

#[test]
fn a_broken_sync_resumes_and_nothing_is_switched_or_deleted_on_trust() {
    let items = ["a", "b", "c"];
    let mut sync = Sync::default();
    sync.received("a");
    assert_eq!(sync.left(&items), ["b", "c"]);
    sync.received("a");
    sync.received("b");
    assert_eq!(sync.left(&items), ["c"]);
    assert!(!may_switch("abc", "abd", true));
    assert!(!may_switch("abc", "abc", false));
    assert!(may_switch("abc", "abc", true));
    assert!(!may_delete_source(true, false));
    assert!(!may_delete_source(false, true));
    assert!(may_delete_source(true, true));
}
