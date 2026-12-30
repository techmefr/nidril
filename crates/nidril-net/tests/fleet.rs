use nidril_core::job::{JobState, Observation};
use nidril_net::{execute, Agent, AgentError, Controller, Refused};
use nidril_pki::{agent_tls, controller_tls, Authority, Keys, Role, Validity};
use nidril_store::Store;
use rustls::pki_types::CertificateDer;
use std::{
    fs,
    net::{SocketAddr, TcpListener},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};
use time::OffsetDateTime;

static ID: AtomicU64 = AtomicU64::new(0);
const NAME: &str = "controller.internal";

fn validity() -> Validity {
    Validity {
        from: OffsetDateTime::now_utc() - time::Duration::hours(1),
        lifetime: time::Duration::hours(2),
    }
}

struct Lab {
    dir: PathBuf,
    authority: Authority,
    controller: Arc<Controller>,
    address: SocketAddr,
}

impl Lab {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "nidril-net-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let authority = Authority::generate(validity()).unwrap();
        let keys = Keys::generate().unwrap();
        let certificate = authority
            .issue(
                &keys.signing_request().unwrap(),
                NAME,
                Role::Controller,
                validity(),
            )
            .unwrap();
        let tls = controller_tls(authority.certificate(), certificate, &keys).unwrap();
        let controller = Arc::new(Controller::new(Store::open(&dir.join("state.db")).unwrap()));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let served = controller.clone();
        thread::spawn(move || served.serve(listener, Arc::new(tls), Duration::from_millis(200)));
        Self {
            dir,
            authority,
            controller,
            address,
        }
    }

    fn certified(&self, authority: &Authority, name: &str) -> (Agent, CertificateDer<'static>) {
        let keys = Keys::generate().unwrap();
        let certificate = authority
            .issue(
                &keys.signing_request().unwrap(),
                name,
                Role::Agent,
                validity(),
            )
            .unwrap();
        let tls = agent_tls(self.authority.certificate(), certificate.clone(), &keys).unwrap();
        (Agent::new(self.address, NAME, tls).unwrap(), certificate)
    }

    fn agent(&self, name: &str) -> Agent {
        let (agent, certificate) = self.certified(&self.authority, name);
        self.controller.enrol(&certificate, name).unwrap();
        agent
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).unwrap();
    }
}

#[test]
fn a_diagnostic_travels_to_the_agent_and_back_once() {
    let lab = Lab::new();
    let agent = lab.agent("lab");
    let id = lab.controller.submit("lab", "request-1").unwrap();
    assert_eq!(lab.controller.submit("lab", "request-1").unwrap(), id);

    assert_eq!(agent.run_once().unwrap(), Some(id));
    assert_eq!(lab.controller.job_state(id).unwrap(), JobState::Succeeded);
    assert!(lab.controller.output(id).unwrap().contains("os=linux"));
    assert_eq!(agent.run_once().unwrap(), None);

    assert!(matches!(
        agent.report(id, false, "replayed"),
        Err(AgentError::Rejected(409))
    ));
    assert_eq!(lab.controller.job_state(id).unwrap(), JobState::Succeeded);
}

#[test]
fn an_agent_neither_receives_nor_reports_the_work_of_another() {
    let lab = Lab::new();
    let other = lab.agent("staging");
    let id = lab.controller.submit("prod", "request-1").unwrap();
    assert_eq!(other.run_once().unwrap(), None);
    assert!(matches!(
        other.report(id, true, "forged"),
        Err(AgentError::Rejected(409))
    ));
    assert_eq!(lab.controller.job_state(id).unwrap(), JobState::Queued);
}

#[test]
fn an_unregistered_or_revoked_certificate_gets_nothing() {
    let lab = Lab::new();
    let (unknown, _) = lab.certified(&lab.authority, "lab");
    let id = lab.controller.submit("lab", "request-1").unwrap();
    assert!(matches!(unknown.run_once(), Err(AgentError::Rejected(403))));

    let agent = lab.agent("lab");
    lab.controller.revoke("lab").unwrap();
    assert!(matches!(agent.run_once(), Err(AgentError::Rejected(403))));
    assert_eq!(lab.controller.job_state(id).unwrap(), JobState::Queued);
}

#[test]
fn a_certificate_from_another_authority_does_not_connect() {
    let lab = Lab::new();
    let foreign = Authority::generate(validity()).unwrap();
    let (agent, certificate) = lab.certified(&foreign, "lab");
    lab.controller.enrol(&certificate, "lab").unwrap();
    assert!(matches!(agent.run_once(), Err(AgentError::Io(_))));
}

#[test]
fn only_listed_actions_exist() {
    assert!(execute("diagnose").is_ok());
    for action in ["sh -c id", "diagnose; id", ""] {
        assert_eq!(execute(action), Err(Refused(action.into())));
    }
}

#[test]
fn a_rollback_reaches_the_executor_and_only_through_it() {
    let lab = Lab::new();
    let (root, source) = (lab.dir.join("deploy"), lab.dir.join("dist"));
    fs::create_dir(&root).unwrap();
    fs::create_dir(&source).unwrap();
    for n in ["a", "b"] {
        fs::write(source.join("index.html"), n).unwrap();
        let revision = n.repeat(40).parse().unwrap();
        nidril_static::deploy(&root, &source, &revision, &Default::default()).unwrap();
    }
    let socket = lab.dir.join("x.sock");
    let listener = nidril_exec::bind(&socket).unwrap();
    let executor = nidril_exec::Executor::new([("blog".to_string(), root.clone())]).unwrap();
    thread::spawn(move || executor.serve(listener));
    let live = || fs::read_to_string(root.join("current/index.html")).unwrap();

    let bare = lab.agent("bare");
    let refused = lab
        .controller
        .submit_action("bare", "1", &format!("rollback blog {}", "b".repeat(40)))
        .unwrap();
    assert_eq!(bare.run_once().unwrap(), Some(refused));
    assert_eq!(lab.controller.job_state(refused).unwrap(), JobState::Failed);
    assert_eq!(live(), "b");

    let agent = lab.agent("lab").with_executor(socket);
    let id = lab
        .controller
        .submit_action("lab", "2", &format!("rollback blog {}", "b".repeat(40)))
        .unwrap();
    assert_eq!(agent.run_once().unwrap(), Some(id));
    assert_eq!(lab.controller.job_state(id).unwrap(), JobState::Succeeded);
    assert_eq!(live(), "a");
    assert_eq!(agent.run_once().unwrap(), None);
    assert!(lab
        .controller
        .submit_action("lab", "3", "sh -c id")
        .is_err());
}

/// A stand-in executor that runs `during` when asked, then answers or hangs up.
fn stand_in(
    lab: &Lab,
    name: &str,
    reply: Option<&'static str>,
    during: impl Fn() + Send + 'static,
) -> PathBuf {
    use std::io::{BufRead, BufReader, Write};
    let socket = lab.dir.join(name);
    let listener = nidril_exec::bind(&socket).unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            during();
            if let Some(reply) = reply {
                stream.write_all(reply.as_bytes()).unwrap();
            }
        }
    });
    socket
}

#[test]
fn a_job_in_doubt_is_flagged_on_the_next_poll_and_can_be_settled() {
    let lab = Lab::new();
    let socket = stand_in(&lab, "lost.sock", None, || {});
    let agent = lab.agent("lab").with_executor(socket);
    let other = lab.agent("staging");
    let id = lab
        .controller
        .submit_action("lab", "1", "status blog")
        .unwrap();
    assert!(matches!(agent.run_once(), Err(AgentError::InDoubt(_))));
    assert_eq!(lab.controller.job_state(id).unwrap(), JobState::Running);
    assert!(matches!(
        other.report(id, false, "forged"),
        Err(AgentError::Rejected(409))
    ));
    assert_eq!(lab.controller.job_state(id).unwrap(), JobState::Running);

    let next = lab.controller.submit("lab", "2").unwrap();
    assert_eq!(agent.run_once().unwrap(), None);
    assert_eq!(lab.controller.job_state(id).unwrap(), JobState::Unknown);
    lab.controller
        .reconcile(id, Observation::NotApplied)
        .unwrap();
    assert_eq!(agent.run_once().unwrap(), Some(next));
}

#[test]
fn a_verdict_that_could_not_be_delivered_is_sent_again() {
    let lab = Lab::new();
    let (agent, certificate) = lab.certified(&lab.authority, "lab");
    lab.controller.enrol(&certificate, "lab").unwrap();
    let controller = lab.controller.clone();
    let socket = stand_in(&lab, "cut.sock", Some("ok\ndone"), move || {
        controller.revoke("lab").unwrap()
    });
    let agent = agent.with_executor(socket);
    let id = lab
        .controller
        .submit_action("lab", "1", "status blog")
        .unwrap();
    assert!(matches!(agent.run_once(), Err(AgentError::Rejected(403))));
    lab.controller.enrol(&certificate, "lab").unwrap();
    assert_eq!(agent.run_once().unwrap(), None);
    assert_eq!(lab.controller.job_state(id).unwrap(), JobState::Succeeded);
    assert_eq!(lab.controller.output(id).unwrap(), "done");
    agent.report(id, true, "done").unwrap();
}

#[test]
fn an_interrupted_submission_is_completed_by_submitting_again() {
    let lab = Lab::new();
    let path = lab.dir.join("interrupted.db");
    Store::open(&path).unwrap().submit("lab", "1").unwrap();
    let controller = Controller::new(Store::open(&path).unwrap());
    let id = controller.submit("lab", "1").unwrap();
    assert_eq!(controller.job_state(id).unwrap(), JobState::Queued);
}

#[test]
fn a_client_sending_byte_after_byte_is_cut_off() {
    use std::io::{ErrorKind, Read, Write};
    let lab = Lab::new();
    let mut slow = std::net::TcpStream::connect(lab.address).unwrap();
    slow.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    // The header of a handshake record whose body never completes.
    slow.write_all(&[0x16, 0x03, 0x01, 0x02, 0x00]).unwrap();
    let started = std::time::Instant::now();
    let mut closed = false;
    while !closed && started.elapsed() < Duration::from_secs(18) {
        let _ = slow.write_all(&[0]);
        closed = match slow.read(&mut [0u8; 64]) {
            Ok(n) => n == 0,
            Err(e) => !matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
        };
    }
    assert!(closed);
}
