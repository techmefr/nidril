use nidril_store::{Store, SCHEMA_VERSION};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

static ID: AtomicU64 = AtomicU64::new(0);

struct Lab(PathBuf);

impl Lab {
    /// A directory holding an initialised controller in `state`.
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "nidril-recovery-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let lab = Self(dir);
        fs::create_dir(lab.path("state")).unwrap();
        assert!(lab.fleet(&["controller-init", "state"]).status.success());
        lab
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn fleet(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_nidril-fleet"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_backup_restores_the_same_authority_settings_and_jobs() {
    let lab = Lab::new();
    for args in [
        &["place", "state", "web", "home", "site", "production"][..],
        &["rule", "state", "ana", "allow", "read", "home"],
        &["submit", "state", "web", "a", "diagnose"],
    ] {
        assert!(lab.fleet(args).status.success(), "{args:?}");
    }
    assert!(lab.fleet(&["backup", "state", "saved"]).status.success());
    assert_eq!(mode(&lab.path("saved")), 0o700);
    assert_eq!(mode(&lab.path("saved/ca.key")), 0o600);
    assert_eq!(mode(&lab.path("saved/state.db")), 0o600);
    let before = text(&lab.fleet(&["export", "state"]));
    let authority = fs::read(lab.path("state/ca.crt")).unwrap();

    let over = lab.fleet(&["restore", "saved", "state"]);
    assert!(
        !over.status.success(),
        "an existing controller was replaced"
    );

    fs::remove_dir_all(lab.path("state")).unwrap();
    fs::create_dir(lab.path("state")).unwrap();
    assert!(lab.fleet(&["restore", "saved", "state"]).status.success());
    assert_eq!(fs::read(lab.path("state/ca.crt")).unwrap(), authority);
    assert_eq!(text(&lab.fleet(&["export", "state"])), before);
    // Waiting at backup time: it may have run since, so it is not run again.
    assert_eq!(text(&lab.fleet(&["job", "state", "1"])).trim(), "Cancelled");
    let checked = lab.fleet(&["doctor", "state"]);
    assert!(checked.status.success(), "{}", text(&checked));
}

#[test]
fn the_export_and_the_diagnosis_show_no_key() {
    let lab = Lab::new();
    let key = fs::read(lab.path("state/ca.key")).unwrap();
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    for command in ["export", "doctor"] {
        let shown = text(&lab.fleet(&[command, "state"]));
        assert!(!shown.is_empty());
        assert!(
            !shown.contains(&hex) && !shown.contains("PRIVATE"),
            "{command}"
        );
    }
}

#[test]
fn doctor_names_what_is_wrong() {
    let lab = Lab::new();
    assert!(lab.fleet(&["doctor", "state"]).status.success());

    let gone = lab.fleet(&["doctor", "state", "127.0.0.1:1"]);
    assert!(!gone.status.success());
    assert!(text(&gone).contains("problem controller: unreachable"));

    let open = fs::Permissions::from_mode(0o644);
    fs::set_permissions(lab.path("state/ca.key"), open).unwrap();
    fs::remove_file(lab.path("state/controller.crt")).unwrap();
    let broken = text(&lab.fleet(&["doctor", "state"]));
    assert!(
        broken.contains("problem ca.key: readable by others"),
        "{broken}"
    );
    assert!(
        broken.contains("problem controller.crt: missing"),
        "{broken}"
    );
}

#[test]
fn a_damaged_or_newer_database_is_reported_and_left_alone() {
    let lab = Lab::new();
    assert!(lab.fleet(&["backup", "state", "saved"]).status.success());
    let database = lab.path("saved/state.db");
    fs::write(&database, b"not a database, whatever its name says").unwrap();
    fs::create_dir(lab.path("empty")).unwrap();
    assert!(!lab.fleet(&["restore", "saved", "empty"]).status.success());
    assert_eq!(fs::read_dir(lab.path("empty")).unwrap().count(), 0);

    let path = lab.path("state/state.db");
    Store::open(&path).unwrap();
    let newer = rusqlite::Connection::open(&path).unwrap();
    newer
        .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    drop(newer);
    let before = fs::read(&path).unwrap();
    let checked = lab.fleet(&["doctor", "state"]);
    assert!(text(&checked).contains("written by a newer release"));
    assert!(!lab
        .fleet(&["submit", "state", "web", "a", "diagnose"])
        .status
        .success());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn restore_wants_an_empty_directory_and_nothing_creates_a_controller_by_mistake() {
    let lab = Lab::new();
    assert!(lab.fleet(&["backup", "state", "saved"]).status.success());
    fs::create_dir(lab.path("dirty")).unwrap();
    fs::write(lab.path("dirty/state.db-wal"), b"old journal").unwrap();
    assert!(!lab.fleet(&["restore", "saved", "dirty"]).status.success());
    assert_eq!(fs::read_dir(lab.path("dirty")).unwrap().count(), 1);

    fs::create_dir(lab.path("typo")).unwrap();
    assert!(!lab.fleet(&["export", "typo"]).status.success());
    assert!(!lab.fleet(&["backup", "typo", "other"]).status.success());
    assert_eq!(fs::read_dir(lab.path("typo")).unwrap().count(), 0);
    assert!(!lab.path("other").exists());
}
