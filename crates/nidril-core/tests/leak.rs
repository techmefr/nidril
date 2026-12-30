use nidril_core::leak::{may_promote, Redactor};

fn redactor() -> Redactor {
    Redactor::new(["canary-7f3a".to_string(), "canary-7f3a-long".to_string()])
}

#[test]
fn a_canary_never_shows_in_logs_and_a_bad_artefact_is_not_promoted() {
    let line = redactor().clean("export TOKEN=canary-7f3a-long # canary-7f3a");
    assert_eq!(line, "export TOKEN=[hidden] # [hidden]");
    let clean = [("log", line.as_str())];
    assert!(may_promote(&redactor(), &clean, true));
    assert!(!may_promote(&redactor(), &clean, false));
    assert!(!may_promote(
        &redactor(),
        &[("artefact", "x canary-7f3a x")],
        true
    ));
}

#[test]
fn a_canary_is_found_in_logs_cache_closure_and_export() {
    let surfaces = [
        ("logs", "a canary-7f3a"),
        ("cache", "b canary-7f3a"),
        ("closure", "c canary-7f3a"),
        ("export", "d canary-7f3a"),
    ];
    assert_eq!(
        redactor().leaks(&surfaces),
        ["logs", "cache", "closure", "export"]
    );
    let cleaned: Vec<String> = surfaces.iter().map(|(_, t)| redactor().clean(t)).collect();
    assert!(cleaned.iter().all(|t| !t.contains("canary")));
}
