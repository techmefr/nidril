use nidril_core::job::{JobState, Observation};
use nidril_net::{Agent, AgentError, Controller};
use nidril_pki::{agent_tls, controller_tls, Authority, Keys, Role, Validity};
use nidril_store::Store;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpListener},
    os::unix::net::UnixListener,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use time::OffsetDateTime;

static ID: AtomicU64 = AtomicU64::new(0);
const NAME: &str = "controller.internal";
const ROLLBACK: &str = "rollback blog aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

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
        Self::with(|controller| controller.backoff(Duration::ZERO))
    }

    fn with(tune: impl FnOnce(Controller) -> Controller) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "nidril-jobs-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let authority = Authority::generate(validity()).unwrap();
        let keys = Keys::generate().unwrap();
        let request = keys.signing_request().unwrap();
        let certificate = authority
            .issue(&request, NAME, Role::Controller, validity())
            .unwrap();
        let tls = controller_tls(authority.certificate(), certificate, &keys).unwrap();
        let store = Store::open(&dir.join("state.db")).unwrap();
        let controller = Arc::new(tune(Controller::new(store)));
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

    fn agent(&self, name: &str) -> Agent {
        let keys = Keys::generate().unwrap();
        let request = keys.signing_request().unwrap();
        let certificate = self
            .authority
            .issue(&request, name, Role::Agent, validity())
            .unwrap();
        let tls = agent_tls(self.authority.certificate(), certificate.clone(), &keys).unwrap();
        self.controller.enrol(&certificate, name).unwrap();
        Agent::new(self.address, NAME, tls).unwrap()
    }

    fn state(&self, id: i64) -> JobState {
        self.controller.job_state(id).unwrap()
    }

    /// An executor that counts requests and answers only when told to; with
    /// no answer it hangs up, as if it died.
    fn executor(&self) -> (PathBuf, mpsc::Sender<bool>, Arc<AtomicUsize>) {
        let path = self.dir.join("executor");
        let listener = UnixListener::bind(&path).unwrap();
        let (answer, told) = mpsc::channel();
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                count.fetch_add(1, Ordering::SeqCst);
                if told.recv().unwrap_or(false) {
                    stream.write_all(b"ok\ndone").unwrap();
                }
            }
        });
        (path, answer, asked)
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn jobs_for_one_agent_are_handed_out_one_at_a_time_in_order() {
    let lab = Lab::new();
    let agent = lab.agent("host");
    let ids: Vec<i64> = ["a", "b", "c"]
        .iter()
        .map(|key| lab.controller.submit("host", key).unwrap())
        .collect();
    assert_eq!(lab.controller.submit("host", "a").unwrap(), ids[0]);
    for id in ids {
        assert_eq!(agent.run_once().unwrap(), Some(id));
    }
    assert_eq!(agent.run_once().unwrap(), None);
}

#[test]
fn a_failed_read_is_tried_three_times_then_left_failed() {
    let lab = Lab::new();
    let agent = lab.agent("host");
    let id = lab
        .controller
        .submit_action("host", "a", "status blog")
        .unwrap();
    for _ in 0..2 {
        assert_eq!(agent.run_once().unwrap(), Some(id));
        assert_eq!(lab.state(id), JobState::Queued);
    }
    assert_eq!(agent.run_once().unwrap(), Some(id));
    assert_eq!(lab.state(id), JobState::Failed);
    assert_eq!(agent.run_once().unwrap(), None);
}

#[test]
fn a_failed_change_is_never_tried_again() {
    let lab = Lab::new();
    let agent = lab.agent("host");
    let id = lab.controller.submit_action("host", "a", ROLLBACK).unwrap();
    assert_eq!(agent.run_once().unwrap(), Some(id));
    assert_eq!(lab.state(id), JobState::Failed);
    assert_eq!(agent.run_once().unwrap(), None);
}

#[test]
fn a_retry_waits_for_its_delay() {
    let lab = Lab::with(|controller| controller.backoff(Duration::from_secs(3600)));
    let agent = lab.agent("host");
    let id = lab
        .controller
        .submit_action("host", "a", "status blog")
        .unwrap();
    assert_eq!(agent.run_once().unwrap(), Some(id));
    assert_eq!(agent.run_once().unwrap(), None);
    assert_eq!(lab.state(id), JobState::Queued);
}

#[test]
fn cancelling_a_running_job_waits_for_what_really_happened() {
    let lab = Lab::new();
    let (socket, answer, _) = lab.executor();
    let agent = lab.agent("host").with_executor(socket);
    let id = lab.controller.submit_action("host", "a", ROLLBACK).unwrap();
    let working = thread::spawn(move || agent.run_once().unwrap());
    while lab.state(id) != JobState::Running {
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(lab.controller.cancel(id).unwrap(), JobState::Running);
    answer.send(true).unwrap();
    assert_eq!(working.join().unwrap(), Some(id));
    assert_eq!(lab.state(id), JobState::Succeeded);
}

#[test]
fn a_job_lost_during_the_change_is_in_doubt_and_never_replayed() {
    let lab = Lab::new();
    let (socket, answer, asked) = lab.executor();
    let agent = lab.agent("host").with_executor(socket);
    let id = lab.controller.submit_action("host", "a", ROLLBACK).unwrap();
    answer.send(false).unwrap();
    assert!(matches!(agent.run_once(), Err(AgentError::InDoubt(lost)) if lost == id));
    assert_eq!(lab.state(id), JobState::Running);

    assert_eq!(agent.run_once().unwrap(), None);
    assert_eq!(lab.state(id), JobState::Unknown);
    lab.controller
        .reconcile(id, Observation::NotApplied)
        .unwrap();
    assert_eq!(lab.state(id), JobState::Failed);
    assert_eq!(agent.run_once().unwrap(), None);
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

#[test]
fn a_running_job_whose_agent_went_silent_is_in_doubt() {
    let lab = Lab::new();
    let (socket, answer, _) = lab.executor();
    let agent = lab.agent("host").with_executor(socket);
    let id = lab.controller.submit_action("host", "a", ROLLBACK).unwrap();
    answer.send(false).unwrap();
    assert!(agent.run_once().is_err());
    assert_eq!(lab.state(id), JobState::Running);

    let past = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        - 3600;
    Store::open(&lab.dir.join("state.db"))
        .unwrap()
        .heartbeat("host", past, "")
        .unwrap();
    assert_eq!(lab.state(id), JobState::Unknown);
}

#[test]
fn a_job_left_waiting_too_long_expires_instead_of_running_late() {
    let lab = Lab::with(|controller| controller.patience(Duration::ZERO));
    let agent = lab.agent("host");
    let id = lab.controller.submit_action("host", "a", ROLLBACK).unwrap();
    assert_eq!(agent.run_once().unwrap(), None);
    assert_eq!(lab.state(id), JobState::Failed);
}

#[test]
fn revoking_an_agent_leaves_its_running_job_in_doubt() {
    let lab = Lab::new();
    let (socket, answer, _) = lab.executor();
    let agent = lab.agent("host").with_executor(socket);
    let id = lab.controller.submit_action("host", "a", ROLLBACK).unwrap();
    answer.send(false).unwrap();
    assert!(agent.run_once().is_err());
    lab.controller.revoke("host").unwrap();
    assert_eq!(lab.state(id), JobState::Unknown);
    lab.controller.reconcile(id, Observation::Applied).unwrap();
    assert_eq!(lab.state(id), JobState::Succeeded);
}

#[test]
fn what_a_job_answered_is_still_there_after_a_restart() {
    let lab = Lab::new();
    let agent = lab.agent("host");
    let id = lab.controller.submit("host", "a").unwrap();
    assert_eq!(agent.run_once().unwrap(), Some(id));
    let answered = lab.controller.output(id).unwrap();
    let store = Store::open(&lab.dir.join("state.db")).unwrap();
    assert_eq!(store.output(id).unwrap(), Some(answered));
}

#[test]
fn a_job_running_past_its_limit_is_in_doubt_and_never_replayed() {
    let lab = Lab::with(|controller| controller.deadline(Duration::ZERO));
    let (socket, answer, asked) = lab.executor();
    let agent = lab.agent("host").with_executor(socket);
    let id = lab.controller.submit_action("host", "a", ROLLBACK).unwrap();
    let working = thread::spawn(move || agent.run_once());
    while asked.load(Ordering::SeqCst) == 0 {
        thread::sleep(Duration::from_millis(20));
    }
    while lab.state(id) == JobState::Running {
        lab.controller.submit("other", "tick").unwrap();
        thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(lab.state(id), JobState::Unknown);
    answer.send(true).unwrap();
    let _ = working.join().unwrap();
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

#[test]
fn a_job_nobody_took_in_time_is_abandoned_and_a_cancelled_one_is_not() {
    let lab = Lab::with(|controller| controller.patience(Duration::ZERO));
    let agent = lab.agent("host");
    let late = lab.controller.submit_action("host", "a", ROLLBACK).unwrap();
    assert_eq!(agent.run_once().unwrap(), None);
    let dropped = lab.controller.submit_action("host", "b", ROLLBACK).unwrap();
    let _ = lab.controller.cancel(dropped).unwrap();
    let job = |id| {
        Store::open(&lab.dir.join("state.db"))
            .unwrap()
            .job(id)
            .unwrap()
    };
    assert!(lab.controller.abandoned(&job(late)).unwrap());
    assert!(!lab.controller.abandoned(&job(dropped)).unwrap());
}
