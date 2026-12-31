use nidril_core::Revision;
use nidril_static::{deploy, Policy};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::PathBuf,
};

fn lab(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("nidril-app-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (source, root) = (base.join("dist"), base.join("root"));
    fs::create_dir_all(source.join("node_modules/.bin")).unwrap();
    fs::create_dir_all(source.join("node_modules/tool")).unwrap();
    fs::create_dir_all(&root).unwrap();
    fs::write(source.join("index.html"), "x").unwrap();
    let run = source.join("node_modules/tool/run.js");
    fs::write(&run, "run").unwrap();
    fs::set_permissions(&run, fs::Permissions::from_mode(0o700)).unwrap();
    symlink("../tool/run.js", source.join("node_modules/.bin/tool")).unwrap();
    (base, source, root)
}

fn revision() -> Revision {
    "a".repeat(40).parse().unwrap()
}

#[test]
fn an_application_keeps_its_inner_links_hidden_names_and_right_to_run() {
    let (base, source, root) = lab("kept");
    assert!(deploy(&root, &source, &revision(), &Policy::default()).is_err());
    deploy(
        &root,
        &source,
        &revision(),
        &Policy::default().application(),
    )
    .unwrap();
    let live = root.join("current/node_modules/.bin/tool");
    assert_eq!(
        fs::read_link(&live).unwrap(),
        PathBuf::from("../tool/run.js")
    );
    assert_eq!(fs::read_to_string(&live).unwrap(), "run");
    assert_eq!(
        fs::metadata(&live).unwrap().permissions().mode() & 0o777,
        0o755
    );
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_link_leaving_the_artifact_is_refused() {
    let (base, source, root) = lab("escape");
    fs::write(base.join("outside"), "secret").unwrap();
    let link = source.join("leak");
    for target in [
        base.join("outside"),
        "../outside".into(),
        "../dist/index.html".into(),
        "missing".into(),
    ] {
        symlink(&target, &link).unwrap();
        let outcome = deploy(
            &root,
            &source,
            &revision(),
            &Policy::default().application(),
        );
        assert!(outcome.is_err(), "{target:?}");
        fs::remove_file(&link).unwrap();
    }
    assert!(!root.join("current").exists());
    fs::remove_dir_all(base).unwrap();
}
