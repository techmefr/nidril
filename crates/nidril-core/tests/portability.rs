use nidril_core::portability::{bundle, compose_plan, export, removes_data};
use std::collections::BTreeMap;

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn an_export_round_trips_supported_fields_without_secrets_and_lists_the_rest() {
    let service = map(&[
        ("name", "web"),
        ("port", "80"),
        ("api_token", "canary-1"),
        ("labels", "x"),
    ]);
    let out = export(&service);
    assert_eq!(out.fields, map(&[("name", "web"), ("port", "80")]));
    assert_eq!(out.unknown, ["labels"]);
    assert_eq!(export(&out.fields).fields, out.fields);
    assert!(!format!("{out:?}").contains("canary"));
}

#[test]
fn a_compose_file_gives_a_plan_that_names_what_is_unsupported() {
    let (kept, unsupported) = compose_plan(&["image", "ports", "privileged", "network_mode"]);
    assert_eq!(kept, ["image", "ports"]);
    assert_eq!(unsupported, ["privileged", "network_mode"]);
}

#[test]
fn a_bundle_holds_no_secret_and_uninstall_keeps_data_unless_planned() {
    let lines = bundle(&map(&[("DB_PASSWORD", "canary-3"), ("region", "home")]));
    assert_eq!(lines, ["DB_PASSWORD=[hidden]", "region=home"]);
    assert!(!removes_data(None));
    assert!(!removes_data(Some(false)));
    assert!(removes_data(Some(true)));
}

#[test]
fn a_malformed_or_traversing_entry_is_rejected_and_the_export_has_no_secret() {
    use nidril_core::intake::{admit, Entry, Kind};
    let entry = Entry {
        path: "../x".into(),
        kind: Kind::File,
    };
    assert!(admit(vec![entry], 1, 10, "sha256:a", "sha256:a").is_err());
    assert!(!format!("{:?}", export(&map(&[("secret", "canary-4")]))).contains("canary"));
}
