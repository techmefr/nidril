use std::{fs, path::PathBuf, process::Command};

fn file(name: &str, text: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("nidril-manifest-{}-{name}", std::process::id()));
    fs::write(&path, text).unwrap();
    path
}

fn nidril(args: &[&str], files: &[&PathBuf]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_nidril"))
        .args(args)
        .args(files)
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.success(), String::from_utf8(text).unwrap())
}

#[test]
fn a_declaration_is_checked_strictly_compared_and_never_shows_a_value() {
    let old = file(
        "old",
        r#"{"version":1,"kind":"service","name":"blog","parameters":{"port":"80","gone":"1"}}"#,
    );
    let new = file(
        "new",
        r#"{"version":1,"kind":"service","name":"blog","parameters":{"port":"81"},"secrets":{"CMS":"cms-read"}}"#,
    );
    let before = fs::read(&old).unwrap();
    let (ok, out) = nidril(&["manifest", "check"], &[&new]);
    assert!(
        ok && out.contains("secrets=1") && out.contains("mode=read-only"),
        "{out}"
    );
    let (ok, out) = nidril(&["manifest", "diff"], &[&old, &new]);
    assert!(ok, "{out}");
    assert_eq!(out, "~ parameters.port\n- parameters.gone\n+ secrets.CMS\n");
    assert_eq!(fs::read(&old).unwrap(), before);

    for (name, text) in [
        (
            "extra",
            r#"{"version":1,"kind":"service","name":"blog","surprise":1}"#,
        ),
        ("kind", r#"{"version":1,"kind":"cluster","name":"blog"}"#),
        ("version", r#"{"version":2,"kind":"service","name":"blog"}"#),
        (
            "inline",
            r#"{"version":1,"kind":"service","name":"blog","parameters":{"DB_PASSWORD":"canary-1"}}"#,
        ),
        (
            "value",
            r#"{"version":1,"kind":"service","name":"blog","secrets":{"A":"Canary-2!"}}"#,
        ),
        (
            "type",
            r#"{"version":"canary-3","kind":"service","name":"blog"}"#,
        ),
    ] {
        let bad = file(name, text);
        let (ok, out) = nidril(&["manifest", "check"], &[&bad]);
        assert!(!ok, "{name}: {out}");
        assert!(!out.to_lowercase().contains("canary"), "{out}");
        fs::remove_file(bad).unwrap();
    }
    fs::remove_file(old).unwrap();
    fs::remove_file(new).unwrap();
}
