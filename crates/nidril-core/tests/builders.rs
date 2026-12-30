use nidril_core::{
    builders::{accept, credentials, may_target},
    placement::{Host, Needs},
};
use std::collections::BTreeMap;

#[test]
fn an_unknown_or_offline_agent_is_never_a_target() {
    let mut host = Host {
        name: "lab".into(),
        zone: "a".into(),
        online: true,
        draining: false,
        free_memory: 4,
        gpus: 0,
        runtimes: vec!["oci".into()],
    };
    let needs = Needs {
        memory: 1,
        gpus: 0,
        runtime: "oci".into(),
    };
    assert!(may_target(&["lab"], &host, &needs));
    assert!(!may_target(&["other"], &host, &needs));
    host.online = false;
    assert!(!may_target(&["lab"], &host, &needs));
}

#[test]
fn a_compromised_builder_gets_only_its_own_credentials() {
    let granted: BTreeMap<String, Vec<String>> = [
        ("small".to_string(), vec!["pull-token".to_string()]),
        ("release".to_string(), vec!["signing-key".to_string()]),
    ]
    .into();
    let greedy = ["pull-token", "signing-key", "root"];
    assert_eq!(credentials("small", &greedy, &granted), ["pull-token"]);
    assert!(credentials("unknown", &greedy, &granted).is_empty());
    assert!(accept("sha256:abc", "sha256:abc"));
    assert!(!accept("sha256:abc", "sha256:abd"));
    assert!(!accept("", ""));
}
