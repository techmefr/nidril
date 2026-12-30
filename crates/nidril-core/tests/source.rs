use nidril_core::source::{admit, Adapter, Credential, OutOfScope, Source};

#[test]
fn every_adapter_hides_its_credential_and_refuses_a_source_out_of_scope() {
    for adapter in [
        Adapter::GitHub,
        Adapter::GitLab,
        Adapter::Gitea,
        Adapter::Forgejo,
        Adapter::PlainGit,
    ] {
        let source = |repository: &str| Source {
            adapter,
            repository: repository.into(),
            credential: Some(Credential::new("canary-token-123")),
        };
        assert!(!format!("{:?}", source("team/web")).contains("canary"));
        assert_eq!(admit(&source("team/web"), &["team/web"]), Ok(()));
        assert_eq!(admit(&source("team/api"), &["team/*"]), Ok(()));
        for outside in [
            "other/web",
            "team",
            "team/../web",
            "team/web/x",
            "teamx/web",
        ] {
            assert_eq!(
                admit(&source(outside), &["team/*"]),
                Err(OutOfScope),
                "{outside}"
            );
        }
    }
}
