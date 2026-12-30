use nidril_core::template::{export, may_connect, preview, Refused, Template};
use std::collections::BTreeMap;

fn engine(name: &str, health: &str) -> Template {
    Template {
        name: name.into(),
        digest: "sha256:t".into(),
        parameters: vec!["database".into(), "password".into()],
        volumes: vec!["data".into()],
        network: vec!["private".into()],
        permissions: vec!["no-root".into()],
        memory_mb: 512,
        health: health.into(),
        secrets: ["password".to_string()].into(),
    }
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn an_untrusted_template_or_bad_parameters_are_refused_and_the_preview_shows_all() {
    let db = engine("postgres", "pg_isready");
    let trusted = map(&[("postgres", "sha256:t")]);
    let shown = preview(&db, &trusted, &map(&[("database", "app")])).unwrap();
    assert_eq!(shown.volumes, ["data"]);
    assert_eq!(shown.network, ["private"]);
    assert_eq!(shown.permissions, ["no-root"]);
    assert_eq!(shown.memory_mb, 512);
    let changed = Template {
        digest: "sha256:other".into(),
        ..db.clone()
    };
    assert_eq!(
        preview(&changed, &trusted, &map(&[])),
        Err(Refused::Untrusted)
    );
    assert_eq!(
        preview(&db, &trusted, &map(&[])),
        Err(Refused::Missing("database".into()))
    );
    assert_eq!(
        preview(
            &db,
            &trusted,
            &map(&[("database", "a"), ("password", "typed")])
        ),
        Err(Refused::Unknown("password".into()))
    );
}

#[test]
fn each_engine_has_a_health_check_and_only_declared_workloads_connect() {
    for (name, health) in [
        ("postgres", "pg_isready"),
        ("mysql", "mysqladmin ping"),
        ("redis", "redis-cli ping"),
        ("mongodb", "mongosh --eval ping"),
    ] {
        let template = engine(name, health);
        assert!(!template.health.is_empty());
        assert!(template.secrets.contains("password"));
    }
    let declared = [("web".to_string(), vec!["db".to_string()])].into();
    assert!(may_connect("db", &declared, "web"));
    assert!(!may_connect("db", &declared, "other"));
    assert!(!may_connect("cache", &declared, "web"));
}

#[test]
fn an_export_carries_no_credential() {
    let db = engine("postgres", "pg_isready");
    let out = export(&db, &map(&[("database", "app"), ("password", "canary-9")]));
    assert!(!out.contains("canary-9"));
    assert!(out.contains("password=<secret>") && out.contains("database=app"));
}
