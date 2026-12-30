use nidril_core::tokens::Tokens;

#[test]
fn a_revoked_token_fails_and_is_written_nowhere() {
    let mut tokens = Tokens::default();
    tokens.issue("ana", "tk-canary-123");
    assert_eq!(tokens.caller("tk-canary-123").as_deref(), Some("ana"));
    tokens.revoke("ana");
    assert_eq!(tokens.caller("tk-canary-123"), None);
    let written = format!("{:?} {:?} {tokens:?}", tokens.export(), tokens.history());
    assert!(!written.contains("canary"), "{written}");
}
