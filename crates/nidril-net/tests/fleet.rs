use nidril_core::job::JobState;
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
        self.controller.enrol(&certificate, name);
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
    lab.controller.revoke("lab");
    assert!(matches!(agent.run_once(), Err(AgentError::Rejected(403))));
    assert_eq!(lab.controller.job_state(id).unwrap(), JobState::Queued);
}

#[test]
fn a_certificate_from_another_authority_does_not_connect() {
    let lab = Lab::new();
    let foreign = Authority::generate(validity()).unwrap();
    let (agent, certificate) = lab.certified(&foreign, "lab");
    lab.controller.enrol(&certificate, "lab");
    assert!(matches!(agent.run_once(), Err(AgentError::Io(_))));
}

#[test]
fn only_listed_actions_exist() {
    assert!(execute("diagnose").is_ok());
    for action in ["sh -c id", "diagnose; id", ""] {
        assert_eq!(execute(action), Err(Refused(action.into())));
    }
}
