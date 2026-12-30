use nidril_core::registry::Registry;

#[test]
fn a_moved_tag_does_not_move_a_release_and_a_bad_login_keeps_the_secret_out() {
    let mut registry = Registry::default();
    registry.push("blog:latest", "sha256:one");
    assert_eq!(registry.release("v1", "blog:latest"), Some("sha256:one"));
    registry.push("blog:latest", "sha256:two");
    assert_eq!(registry.pinned("v1"), Some("sha256:one"));
    assert_eq!(registry.release("v1", "blog:latest"), Some("sha256:one"));
    assert!(!registry.login("ci", "canary-wrong", "canary-right"));
    assert_eq!(registry.log, ["login refused for ci"]);
}
