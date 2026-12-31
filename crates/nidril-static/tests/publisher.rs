#![cfg(unix)]
use nidril_core::Revision;
use nidril_static::{deploy, inspect, leftovers, rollback, status, Leftover, Policy};
use std::{
    fs,
    os::unix::fs::symlink,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static ID: AtomicU64 = AtomicU64::new(0);

struct Lab {
    base: PathBuf,
    root: PathBuf,
    source: PathBuf,
}
impl Lab {
    fn new() -> Self {
        let base = std::env::temp_dir().join(format!(
            "nidril-test-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&base).unwrap();
        let root = base.join("deploy");
        let source = base.join("dist");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&source).unwrap();
        fs::write(source.join("index.html"), "first").unwrap();
        Self { base, root, source }
    }
    fn rev(n: char) -> Revision {
        n.to_string().repeat(40).parse().unwrap()
    }
    fn content(&self) -> String {
        fs::read_to_string(self.root.join("current/index.html")).unwrap()
    }
}
impl Drop for Lab {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.base).unwrap();
    }
}

#[test]
fn plan_is_read_only() {
    let lab = Lab::new();
    assert_eq!(inspect(&lab.source, &Policy::default()).unwrap().files, 1);
    assert_eq!(fs::read_dir(&lab.root).unwrap().count(), 0);
}

#[test]
fn publish_then_rollback_retains_both_versions() {
    let lab = Lab::new();
    let a = Lab::rev('a');
    let b = Lab::rev('b');
    assert_eq!(
        deploy(&lab.root, &lab.source, &a, &Policy::default())
            .unwrap()
            .current,
        Some(a.clone())
    );
    assert_eq!(lab.content(), "first");
    fs::write(lab.source.join("index.html"), "second").unwrap();
    let after = deploy(&lab.root, &lab.source, &b, &Policy::default()).unwrap();
    assert_eq!(after.current, Some(b.clone()));
    assert_eq!(after.previous, Some(a.clone()));
    assert_eq!(lab.content(), "second");
    let restored = rollback(&lab.root).unwrap();
    assert_eq!(restored.current, Some(a));
    assert_eq!(restored.previous, Some(b));
    assert_eq!(lab.content(), "first");
    assert!(fs::read_to_string(lab.root.join("audit.log"))
        .unwrap()
        .contains("rollback_activated"));
}

#[test]
fn reject_duplicate_release_without_overwriting() {
    let lab = Lab::new();
    let a = Lab::rev('a');
    deploy(&lab.root, &lab.source, &a, &Policy::default()).unwrap();
    fs::write(lab.source.join("index.html"), "replacement").unwrap();
    assert!(deploy(&lab.root, &lab.source, &a, &Policy::default()).is_err());
    assert_eq!(lab.content(), "first");
}

#[test]
fn invalid_artifact_preserves_current() {
    let lab = Lab::new();
    let a = Lab::rev('a');
    deploy(&lab.root, &lab.source, &a, &Policy::default()).unwrap();
    fs::remove_file(lab.source.join("index.html")).unwrap();
    assert!(deploy(&lab.root, &lab.source, &Lab::rev('b'), &Policy::default()).is_err());
    assert_eq!(lab.content(), "first");
    assert_eq!(status(&lab.root).unwrap().current, Some(a));
}

#[test]
fn reject_symlink_and_hidden_file() {
    let lab = Lab::new();
    symlink(lab.source.join("index.html"), lab.source.join("alias")).unwrap();
    assert!(inspect(&lab.source, &Policy::default()).is_err());
    fs::remove_file(lab.source.join("alias")).unwrap();
    fs::write(lab.source.join(".env"), "test-placeholder").unwrap();
    assert!(inspect(&lab.source, &Policy::default()).is_err());
}

#[test]
fn excluded_root_directory_is_not_published() {
    let lab = Lab::new();
    let policy = Policy::excluding(["preview"]).unwrap();
    fs::create_dir(lab.source.join("preview")).unwrap();
    fs::write(lab.source.join("preview/index.html"), "synthetic").unwrap();
    fs::create_dir(lab.source.join("learn")).unwrap();
    fs::write(lab.source.join("learn/index.html"), "course").unwrap();
    assert_eq!(inspect(&lab.source, &policy).unwrap().files, 2);
    deploy(&lab.root, &lab.source, &Lab::rev('a'), &policy).unwrap();
    assert!(!lab.root.join("current/preview").exists());
    assert!(lab.root.join("current/learn/index.html").exists());
}

#[test]
fn default_policy_keeps_a_legitimate_preview_directory() {
    let lab = Lab::new();
    fs::create_dir(lab.source.join("preview")).unwrap();
    fs::write(lab.source.join("preview/index.html"), "real page").unwrap();
    deploy(&lab.root, &lab.source, &Lab::rev('a'), &Policy::default()).unwrap();
    assert!(lab.root.join("current/preview/index.html").exists());
}

#[test]
fn policy_refuses_names_that_are_not_one_visible_component() {
    for name in ["", ".", "..", ".git", "a/b", "/abs"] {
        assert!(Policy::excluding([name]).is_err(), "{name:?}");
    }
}

#[test]
fn staging_failure_preserves_current() {
    let lab = Lab::new();
    let a = Lab::rev('a');
    let b = Lab::rev('b');
    deploy(&lab.root, &lab.source, &a, &Policy::default()).unwrap();
    fs::create_dir(lab.root.join("releases").join(format!(".stage-{b}"))).unwrap();
    fs::write(lab.source.join("index.html"), "second").unwrap();
    assert!(deploy(&lab.root, &lab.source, &b, &Policy::default()).is_err());
    assert_eq!(lab.content(), "first");
    assert_eq!(status(&lab.root).unwrap().current, Some(a));
}

#[test]
fn held_lock_also_refuses_rollback() {
    let lab = Lab::new();
    let a = Lab::rev('a');
    let b = Lab::rev('b');
    deploy(&lab.root, &lab.source, &a, &Policy::default()).unwrap();
    fs::write(lab.source.join("index.html"), "second").unwrap();
    deploy(&lab.root, &lab.source, &b, &Policy::default()).unwrap();
    fs::write(lab.root.join(".nidril-lock"), "").unwrap();
    assert!(rollback(&lab.root).is_err());
    assert_eq!(lab.content(), "second");
}

#[test]
fn audit_log_never_records_artifact_content() {
    let lab = Lab::new();
    let canary = "canary-9f3c2a71";
    fs::write(lab.source.join("index.html"), canary).unwrap();
    fs::write(lab.source.join(format!("{canary}.txt")), canary).unwrap();
    deploy(&lab.root, &lab.source, &Lab::rev('a'), &Policy::default()).unwrap();
    let audit = fs::read_to_string(lab.root.join("audit.log")).unwrap();
    assert!(audit.contains("deploy_activated"));
    assert!(!audit.contains(canary));
}

#[test]
fn stale_lock_refuses_second_mutation() {
    let lab = Lab::new();
    fs::write(lab.root.join(".nidril-lock"), "").unwrap();
    assert!(deploy(&lab.root, &lab.source, &Lab::rev('a'), &Policy::default()).is_err());
    assert!(!lab.root.join("current").exists());
}

#[test]
fn invalid_pointer_is_not_followed() {
    let lab = Lab::new();
    symlink(&lab.source, lab.root.join("current")).unwrap();
    assert!(status(&lab.root).is_err());
    assert!(deploy(&lab.root, &lab.source, &Lab::rev('a'), &Policy::default()).is_err());
}

#[test]
fn no_previous_release_no_rollback() {
    let lab = Lab::new();
    deploy(&lab.root, &lab.source, &Lab::rev('a'), &Policy::default()).unwrap();
    assert!(rollback(&lab.root).is_err());
    assert_eq!(lab.content(), "first");
}

#[test]
fn do_not_deploy_from_within_root() {
    let lab = Lab::new();
    let nested = lab.root.join("dist");
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("index.html"), "unsafe layout").unwrap();
    assert!(deploy(&lab.root, &nested, &Lab::rev('a'), &Policy::default()).is_err());
}

#[test]
fn an_interrupted_mutation_is_reported_and_left_in_place() {
    let lab = Lab::new();
    assert!(leftovers(&lab.root).unwrap().is_empty());
    let b = Lab::rev('b');
    let stage = lab.root.join("releases").join(format!(".stage-{b}"));
    fs::create_dir_all(&stage).unwrap();
    fs::write(lab.root.join(".nidril-lock"), "").unwrap();
    symlink("releases/none", lab.root.join(".current.new")).unwrap();
    assert_eq!(
        leftovers(&lab.root).unwrap(),
        [
            Leftover::Lock,
            Leftover::PointerTemp(".current.new".into()),
            Leftover::Staging(format!(".stage-{b}")),
        ]
    );
    assert!(stage.exists());
}

#[test]
fn a_release_stranded_by_a_failed_activation_can_be_published_again() {
    let lab = Lab::new();
    deploy(&lab.root, &lab.source, &Lab::rev('a'), &Policy::default()).unwrap();
    let stranded = lab.root.join("releases").join(Lab::rev('b').to_string());
    fs::create_dir(&stranded).unwrap();
    fs::write(stranded.join("index.html"), "other").unwrap();
    fs::write(lab.source.join("index.html"), "second").unwrap();
    assert!(deploy(&lab.root, &lab.source, &Lab::rev('b'), &Policy::default()).is_err());
    assert_eq!(lab.content(), "first");
    fs::write(stranded.join("index.html"), "second").unwrap();
    deploy(&lab.root, &lab.source, &Lab::rev('b'), &Policy::default()).unwrap();
    assert_eq!(lab.content(), "second");
}

#[test]
fn a_leftover_pointer_stops_a_deployment_before_any_release_is_written() {
    let lab = Lab::new();
    deploy(&lab.root, &lab.source, &Lab::rev('a'), &Policy::default()).unwrap();
    symlink("releases/none", lab.root.join(".current.new")).unwrap();
    assert!(deploy(&lab.root, &lab.source, &Lab::rev('b'), &Policy::default()).is_err());
    assert!(!lab
        .root
        .join("releases")
        .join(Lab::rev('b').to_string())
        .exists());
}

#[test]
fn the_history_tells_what_happened_and_skips_torn_lines() {
    let lab = Lab::new();
    assert!(nidril_static::history(&lab.root).unwrap().is_empty());
    deploy(&lab.root, &lab.source, &Lab::rev('a'), &Policy::default()).unwrap();
    let journal = lab.root.join("audit.log");
    let mut text = fs::read_to_string(&journal).unwrap();
    text.push_str("12\tdeploy_req");
    fs::write(&journal, text).unwrap();
    let events = nidril_static::history(&lab.root).unwrap();
    let actions: Vec<_> = events.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(actions, ["deploy_requested", "deploy_activated"]);
    assert_eq!(events[0].revision, Lab::rev('a'));
}

fn nothing_outside_is_published_while(
    swap: impl Fn(&std::path::Path, &std::path::Path) + Send + Sync,
) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let base = std::env::temp_dir().join(format!(
        "nidril-swap-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let (root, source, outside) = (base.join("deploy"), base.join("dist"), base.join("out"));
    for dir in [&root, &source.join("d"), &outside] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(source.join("index.html"), "page").unwrap();
    std::fs::write(source.join("d/x"), "public").unwrap();
    std::fs::write(outside.join("x"), "secret").unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                swap(&base, &source);
            }
        });
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for n in 0..400 {
                let revision = format!("{n:040x}").parse().unwrap();
                if deploy(&root, &source, &revision, &Policy::default()).is_ok() {
                    let release = root.join("current/d/x");
                    if let Ok(text) = std::fs::read_to_string(release) {
                        assert_eq!(text, "public", "deployment {n}");
                    }
                }
            }
        }));
        done.store(true, Ordering::Relaxed);
        outcome.unwrap();
    });
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_file_swapped_for_a_link_during_the_copy_never_publishes_what_it_points_to() {
    nothing_outside_is_published_while(|base, source| {
        let next = base.join("next");
        std::os::unix::fs::symlink(base.join("out/x"), &next).unwrap();
        std::fs::rename(&next, source.join("d/x")).unwrap();
        std::fs::write(&next, "public").unwrap();
        std::fs::rename(&next, source.join("d/x")).unwrap();
    });
}

#[test]
fn a_directory_swapped_for_a_link_during_the_copy_never_publishes_what_it_points_to() {
    nothing_outside_is_published_while(|base, source| {
        let kept = base.join("kept");
        std::fs::rename(source.join("d"), &kept).unwrap();
        std::os::unix::fs::symlink(base.join("out"), source.join("d")).unwrap();
        std::fs::remove_file(source.join("d")).unwrap();
        std::fs::rename(&kept, source.join("d")).unwrap();
    });
}
