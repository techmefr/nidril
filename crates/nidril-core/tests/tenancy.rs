use nidril_core::tenancy::{may_reach, Access, Tenants};

#[test]
fn another_tenant_gives_no_access_and_removal_closes_sessions() {
    let mut tenants = Tenants::default();
    tenants.invite("acme", "ana@example.org");
    assert!(!tenants.may_enter("other", "ana@example.org"));
    assert!(!tenants.sign_in("other", "ana@example.org", "s0"));
    assert!(tenants.sign_in("acme", "ana@example.org", "s1"));
    assert!(tenants.holds("acme", "ana@example.org", "s1"));
    tenants.remove("acme", "ana@example.org");
    assert!(!tenants.may_enter("acme", "ana@example.org"));
    assert!(!tenants.holds("acme", "ana@example.org", "s1"));
}

#[test]
fn a_signed_in_route_refuses_a_session_without_its_scope() {
    assert!(may_reach(Access::Public, "wiki", None));
    assert!(!may_reach(Access::SignedIn, "wiki", None));
    assert!(!may_reach(Access::SignedIn, "wiki", Some(&["blog"])));
    assert!(may_reach(Access::SignedIn, "wiki", Some(&["wiki"])));
}
