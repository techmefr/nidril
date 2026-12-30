use nidril_core::session::{check, Denied, Session};

fn session() -> Session {
    Session {
        principal: "ana".into(),
        expires_at: 1_000,
        authenticated_at: 100,
    }
}

#[test]
fn no_session_or_an_expired_one_is_401_and_destroying_needs_a_fresh_proof() {
    assert_eq!(
        check(None, false, 300, 200).map_err(Denied::status),
        Err(401)
    );
    let held = session();
    assert_eq!(
        check(Some(&held), false, 300, 1_000),
        Err(Denied::Unauthenticated)
    );
    assert!(check(Some(&held), false, 300, 900).is_ok());
    assert!(check(Some(&held), true, 300, 399).is_ok());
    assert_eq!(
        check(Some(&held), true, 300, 400),
        Err(Denied::Reauthenticate)
    );
}
