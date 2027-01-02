use nidril_core::job::{JobState::*, Observation};
use nidril_store::{Store, StoreError, SCHEMA_VERSION};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static ID: AtomicU64 = AtomicU64::new(0);

struct Lab(PathBuf);
impl Lab {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "nidril-store-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn open(&self) -> Store {
        Store::open(&self.0.join("state.db")).unwrap()
    }
}
impl Drop for Lab {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn running(store: &mut Store, target: &str, key: &str) -> i64 {
    let id = store.submit(target, key).unwrap().job.id;
    for state in [Planned, Queued, Running] {
        store.advance(id, state).unwrap();
    }
    id
}

#[test]
fn the_same_request_makes_one_job_even_after_reopening() {
    let lab = Lab::new();
    let first = lab.open().submit("site", "push-abc").unwrap();
    let again = lab.open().submit("site", "push-abc").unwrap();
    assert!(first.created);
    assert!(!again.created);
    assert_eq!(first.job, again.job);
    assert!(matches!(
        lab.open().submit("other", "push-abc"),
        Err(StoreError::KeyReused(_))
    ));
}

#[test]
fn an_illegal_transition_leaves_the_job_unchanged() {
    let lab = Lab::new();
    let mut store = lab.open();
    let id = store.submit("site", "a").unwrap().job.id;
    assert!(matches!(
        store.advance(id, Succeeded),
        Err(StoreError::Illegal(_))
    ));
    assert_eq!(store.job(id).unwrap().state, Requested);
}

#[test]
fn two_changes_of_one_target_never_overlap() {
    let lab = Lab::new();
    let mut store = lab.open();
    let first = running(&mut store, "site", "a");
    let second = store.submit("site", "b").unwrap().job.id;
    store.advance(second, Planned).unwrap();
    store.advance(second, Queued).unwrap();
    assert!(matches!(
        store.advance(second, Running),
        Err(StoreError::TargetBusy(_))
    ));
    assert_eq!(store.job(second).unwrap().state, Queued);
    running(&mut store, "elsewhere", "c");
    store.advance(first, Succeeded).unwrap();
    assert_eq!(store.advance(second, Running).unwrap().state, Running);
}

#[test]
fn a_restart_leaves_running_work_in_doubt_and_holds_the_target() {
    let lab = Lab::new();
    let first = running(&mut lab.open(), "site", "a");
    let mut store = lab.open();
    assert_eq!(store.recover().unwrap(), 1);
    assert_eq!(store.job(first).unwrap().state, Unknown);

    let second = store.submit("site", "b").unwrap().job.id;
    store.advance(second, Planned).unwrap();
    store.advance(second, Queued).unwrap();
    assert!(matches!(
        store.advance(second, Running),
        Err(StoreError::TargetBusy(_))
    ));

    store.reconcile(first, Observation::NotApplied).unwrap();
    assert_eq!(store.job(first).unwrap().state, Failed);
    store.advance(second, Running).unwrap();
}

#[test]
fn a_newer_schema_is_refused_without_being_touched() {
    let lab = Lab::new();
    let path = lab.0.join("state.db");
    let newer = rusqlite::Connection::open(&path).unwrap();
    newer
        .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    drop(newer);
    let before = fs::read(&path).unwrap();
    assert!(matches!(
        Store::open(&path),
        Err(StoreError::NewerSchema(_))
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn cancelling_waits_for_a_safe_point_once_running() {
    let lab = Lab::new();
    let mut store = lab.open();
    let waiting = store.submit("site", "a").unwrap().job.id;
    assert_eq!(store.request_cancel(waiting).unwrap().state, Cancelled);

    let active = running(&mut store, "site", "b");
    assert_eq!(store.request_cancel(active).unwrap().state, Running);
    assert!(lab.open().cancel_requested(active).unwrap());
    assert_eq!(store.advance(active, Cancelled).unwrap().state, Cancelled);
    assert!(store.request_cancel(active).is_err());
}

#[test]
fn a_first_schema_is_migrated_without_losing_its_jobs() {
    let lab = Lab::new();
    let old = rusqlite::Connection::open(lab.0.join("state.db")).unwrap();
    old.execute_batch(
        "CREATE TABLE jobs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            target TEXT NOT NULL,
            idempotency_key TEXT NOT NULL UNIQUE,
            state TEXT NOT NULL,
            cancel_requested INTEGER NOT NULL DEFAULT 0
        );
        CREATE UNIQUE INDEX one_active_job_per_target ON jobs (target)
            WHERE state IN ('running', 'unknown');
        CREATE TABLE transitions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            job INTEGER NOT NULL REFERENCES jobs (id),
            state TEXT NOT NULL,
            at INTEGER NOT NULL DEFAULT (unixepoch())
        );
        INSERT INTO jobs (target, idempotency_key, state) VALUES ('site', 'a', 'queued');
        PRAGMA user_version = 1;",
    )
    .unwrap();
    drop(old);
    let job = lab.open().job(1).unwrap();
    assert_eq!((job.state, job.action.as_str()), (Queued, "diagnose"));
    assert_eq!(lab.open().job(1).unwrap(), job);
}

#[test]
fn a_key_cannot_be_reused_for_another_action() {
    let lab = Lab::new();
    let mut store = lab.open();
    store.submit_action("site", "a", "status blog").unwrap();
    assert!(matches!(
        store.submit_action("site", "a", "rollback blog"),
        Err(StoreError::KeyReused(_))
    ));
}

#[test]
fn an_altered_or_shortened_audit_trail_is_seen() {
    let path = std::env::temp_dir().join(format!("nidril-trail-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut store = Store::open(&path).unwrap();
    let job = store
        .submit_by("lab", "k1", "status blog", "ana")
        .unwrap()
        .job;
    for (reference, allowed) in [("k1", true), ("k2", false), ("k3", true)] {
        store
            .record_decision(&nidril_store::Decision {
                actor: "ana".into(),
                verb: "plan".into(),
                target: "lab".into(),
                resource: "blog".into(),
                reference: reference.into(),
                allowed,
                at: 0,
            })
            .unwrap();
    }
    let sound = store.verify_trail(None).unwrap();
    assert_eq!((sound.entries, sound.broken), (3, None));
    let exported = store.export_trail().unwrap();
    assert!(exported[0].result.is_some() && job.id > 0);
    assert_eq!(exported[1].result, None);

    let raw = rusqlite::Connection::open(&path).unwrap();
    raw.execute("DELETE FROM audit WHERE id = 3", []).unwrap();
    assert!(!store.verify_trail(Some(&sound.head)).unwrap().holds);
    raw.execute("UPDATE audit SET allowed = 1 WHERE id = 2", [])
        .unwrap();
    assert_eq!(store.verify_trail(None).unwrap().broken, Some(2));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn repeated_readings_are_forgotten_and_nothing_else_is() {
    let lab = Lab::new();
    let mut store = lab.open();
    let mut ended = |target: &str, key: &str, action: &str| {
        let id = store.submit_action(target, key, action).unwrap().job.id;
        for state in [Planned, Queued, Running, Succeeded] {
            store.advance(id, state).unwrap();
        }
        id
    };
    let read = ended("web", "a", "build shop 4 0");
    let others = [
        ended("web", "b", "build shop 4"),
        ended("web", "c", "builds shop"),
        ended("db", "d", "build shop 4 0"),
    ];
    let waiting = store
        .submit_action("web", "e", "build shop 4 9")
        .unwrap()
        .job
        .id;
    assert_eq!(store.forget("web", "build * * *", 60).unwrap(), 0);
    assert_eq!(store.forget("web", "build * * *", 0).unwrap(), 1);
    assert!(store.job(read).is_err() && store.times(read).unwrap().is_empty());
    for id in others.into_iter().chain([waiting]) {
        assert!(store.job(id).is_ok(), "{id}");
    }
}
