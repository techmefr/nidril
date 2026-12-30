use nidril_core::preview::{open, removable, Refused, Resource};

#[test]
fn two_pull_requests_share_neither_route_nor_namespace() {
    let secrets = vec!["preview-token".to_string()];
    let first = open("blog", 1, false, &secrets, 0, 3).unwrap();
    let second = open("blog", 2, false, &secrets, 1, 3).unwrap();
    assert_ne!(first.namespace, second.namespace);
    assert_ne!(first.route, second.route);
    assert_eq!(first.secrets, secrets);
}

#[test]
fn a_fork_gets_no_secret_and_the_quota_refuses_the_next_preview() {
    let secrets = vec!["preview-token".to_string()];
    assert!(open("blog", 3, true, &secrets, 0, 3)
        .unwrap()
        .secrets
        .is_empty());
    assert_eq!(open("blog", 4, false, &secrets, 3, 3), Err(Refused::Quota));
}

#[test]
fn closing_removes_only_what_the_preview_made_and_nothing_shared() {
    let resource = |name: &str, preview_of, shared| Resource {
        name: name.into(),
        preview_of,
        shared,
    };
    let resources = [
        resource("web-1", Some(1), false),
        resource("fixtures", Some(1), true),
        resource("web-2", Some(2), false),
        resource("production-db", None, false),
    ];
    assert_eq!(removable(&resources, 1), ["web-1"]);
}
