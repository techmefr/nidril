use nidril_core::Revision;
use nidril_exec::{bind, request, Action, Executor, Refused, RequestError};
use nidril_static::{deploy, Policy};
use std::{
    fs,
    io::{Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixStream},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    thread,
};

static ID: AtomicU64 = AtomicU64::new(0);

fn revision(n: char) -> Revision {
    n.to_string().repeat(40).parse().unwrap()
}

struct Lab {
    base: PathBuf,
    root: PathBuf,
    socket: PathBuf,
}

impl Lab {
    fn new() -> Self {
        let base = std::env::temp_dir().join(format!(
            "nx-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        let (root, source) = (base.join("deploy"), base.join("dist"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir(&source).unwrap();
        for n in ['a', 'b'] {
            fs::write(source.join("index.html"), n.to_string()).unwrap();
            deploy(&root, &source, &revision(n), &Policy::default()).unwrap();
        }
        let socket = base.join("exec.sock");
        let listener = bind(&socket).unwrap();
        let executor = Executor::new([("blog".to_string(), root.clone())]).unwrap();
        thread::spawn(move || executor.serve(listener));
        Self { base, root, socket }
    }

    fn live(&self) -> String {
        fs::read_to_string(self.root.join("current/index.html")).unwrap()
    }

    fn raw(&self, line: &str) -> String {
        let mut stream = UnixStream::connect(&self.socket).unwrap();
        stream.write_all(line.as_bytes()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap_or_default();
        reply
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.base).unwrap();
    }
}

#[test]
fn status_reads_and_rollback_restores_a_declared_application() {
    let lab = Lab::new();
    let status = request(&lab.socket, &Action::Status("blog".into())).unwrap();
    assert!(status
        .unwrap()
        .starts_with(&format!("current={}", revision('b'))));
    assert_eq!(lab.live(), "b");
    let restored = request(&lab.socket, &Action::Rollback("blog".into())).unwrap();
    assert!(restored
        .unwrap()
        .starts_with(&format!("current={}", revision('a'))));
    assert_eq!(lab.live(), "a");
}

#[test]
fn anything_outside_the_list_or_the_perimeter_changes_nothing() {
    let lab = Lab::new();
    for line in [
        "sh -c id\n",
        "rollback ../deploy\n",
        "rollback /etc\n",
        "rollback blog; id\n",
        "rollback blog",
    ] {
        let mut reply = String::new();
        if line.ends_with('\n') {
            reply = lab.raw(line);
            assert_eq!(reply, "failed\naction refused", "{line:?}");
        }
        assert!(!reply.starts_with("ok"));
    }
    assert!(!lab.raw(&"x".repeat(100)).starts_with("ok"));
    let unknown = request(&lab.socket, &Action::Rollback("other".into())).unwrap();
    assert_eq!(unknown, Err("unknown application".into()));
    assert_eq!(lab.live(), "b");
}

#[test]
fn the_socket_is_closed_to_other_users_and_never_replaces_a_file() {
    let lab = Lab::new();
    let mode = fs::metadata(&lab.socket).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o660);
    assert!(bind(&lab.socket).is_err());
}

#[test]
fn an_unreachable_executor_is_reported_as_nothing_done() {
    let action = Action::Rollback("blog".into());
    let outcome = request(&PathBuf::from("/nonexistent/exec.sock"), &action);
    assert!(matches!(outcome, Err(RequestError::NotSent(_))));
}

#[test]
fn only_absolute_roots_and_plain_names_can_be_declared() {
    for (name, root) in [("Blog", "/srv/a"), ("../x", "/srv/a"), ("blog", "relative")] {
        let declared = Executor::new([(name.to_string(), PathBuf::from(root))]);
        assert!(matches!(declared, Err(Refused)), "{name} {root}");
    }
}
