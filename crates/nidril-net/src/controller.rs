use crate::wire;
use aws_lc_rs::digest::{digest, SHA256};
use nidril_core::job::{JobState, Observation};
use nidril_store::{Job, Store, StoreError};
use rustls::{pki_types::CertificateDer, ServerConfig, ServerConnection, StreamOwned};
use std::{
    collections::BTreeMap,
    fmt, io,
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

const MAX_CONNECTIONS: usize = 32;
/// Long polls leave room for result reports.
const MAX_POLLS: usize = 24;
const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// For the handshake and the whole request, however slowly it arrives.
const REQUEST_DEADLINE: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub enum ControllerError {
    Store(StoreError),
    /// The job does not belong to the agent reporting on it.
    NotYours,
    UnknownAction,
    /// The job was never handed out, or is already settled differently.
    NotExpected,
}

impl fmt::Display for ControllerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(e) => e.fmt(f),
            Self::NotYours => f.write_str("job belongs to another agent"),
            Self::UnknownAction => f.write_str("unknown action"),
            Self::NotExpected => f.write_str("no report is expected for this job"),
        }
    }
}
impl std::error::Error for ControllerError {}

impl From<StoreError> for ControllerError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

struct State {
    store: Store,
    agents: BTreeMap<Vec<u8>, String>,
    outputs: BTreeMap<i64, String>,
}

pub struct Controller {
    state: Mutex<State>,
    open: AtomicUsize,
    polling: AtomicUsize,
}

fn fingerprint(certificate: &CertificateDer<'_>) -> Vec<u8> {
    digest(&SHA256, certificate.as_ref()).as_ref().to_vec()
}

impl Controller {
    /// Running jobs are left as they are: their agents may still answer.
    pub fn new(store: Store) -> Self {
        Self {
            state: Mutex::new(State {
                store,
                agents: BTreeMap::new(),
                outputs: BTreeMap::new(),
            }),
            open: AtomicUsize::new(0),
            polling: AtomicUsize::new(0),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A certificate from the authority is not enough: it must be registered.
    pub fn enrol(&self, certificate: &CertificateDer<'_>, agent: &str) {
        self.state()
            .agents
            .insert(fingerprint(certificate), agent.into());
    }

    pub fn revoke(&self, agent: &str) {
        self.state().agents.retain(|_, name| name != agent);
    }

    /// Queue a diagnostic for an agent. The same key returns the same job.
    pub fn submit(&self, agent: &str, key: &str) -> Result<i64, ControllerError> {
        self.submit_action(agent, key, "diagnose")
    }

    /// Queue one of the listed actions; anything else is refused here already.
    /// A submission interrupted part way is completed by submitting it again.
    pub fn submit_action(
        &self,
        agent: &str,
        key: &str,
        action: &str,
    ) -> Result<i64, ControllerError> {
        if action != "diagnose" && action.parse::<nidril_exec::Action>().is_err() {
            return Err(ControllerError::UnknownAction);
        }
        let mut state = self.state();
        let mut job = state.store.submit_action(agent, key, action)?.job;
        if job.state == JobState::Requested {
            job = state.store.advance(job.id, JobState::Planned)?;
        }
        if job.state == JobState::Planned {
            job = state.store.advance(job.id, JobState::Queued)?;
        }
        Ok(job.id)
    }

    pub fn job_state(&self, id: i64) -> Result<JobState, ControllerError> {
        Ok(self.state().store.job(id)?.state)
    }

    pub fn output(&self, id: i64) -> Option<String> {
        self.state().outputs.get(&id).cloned()
    }

    /// Settle a job in doubt after an operator looked at the target.
    pub fn reconcile(&self, id: i64, observed: Observation) -> Result<(), ControllerError> {
        self.state().store.reconcile(id, observed)?;
        Ok(())
    }

    /// Cancel a job that has not started; a running one is only flagged.
    pub fn cancel(&self, id: i64) -> Result<JobState, ControllerError> {
        Ok(self.state().store.request_cancel(id)?.state)
    }

    fn agent_of(&self, peer: &[u8]) -> Option<String> {
        self.state().agents.get(peer).cloned()
    }

    /// An agent asks for work only once it has dealt with the previous job:
    /// one still running is therefore in doubt.
    fn doubt_unreported(&self, agent: &str) -> Result<(), ControllerError> {
        let mut state = self.state();
        if let Some(job) = state.store.running(agent)? {
            state.store.advance(job.id, JobState::Unknown)?;
        }
        Ok(())
    }

    /// Registration is checked under the same lock as the handout, so a
    /// revocation also stops a poll already open.
    fn take(&self, peer: &[u8]) -> Result<Option<Job>, ControllerError> {
        let mut state = self.state();
        let Some(agent) = state.agents.get(peer).cloned() else {
            return Ok(None);
        };
        let Some(job) = state.store.next_queued(&agent)? else {
            return Ok(None);
        };
        match state.store.advance(job.id, JobState::Running) {
            Ok(job) => Ok(Some(job)),
            Err(StoreError::TargetBusy(_)) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn report(&self, agent: &str, id: i64, body: &str) -> Result<(), ControllerError> {
        let mut state = self.state();
        let job = state.store.job(id)?;
        if job.target != agent {
            return Err(ControllerError::NotYours);
        }
        let (verdict, output) = body.split_once('\n').unwrap_or((body, ""));
        let (next, observed) = if verdict == "ok" {
            (JobState::Succeeded, Observation::Applied)
        } else {
            (JobState::Failed, Observation::NotApplied)
        };
        match job.state {
            JobState::Running => {
                state.store.advance(id, next)?;
            }
            JobState::Unknown => {
                state.store.reconcile(id, observed)?;
            }
            // The same report again: its acknowledgement was lost.
            done if done == next && state.outputs.get(&id).is_some_and(|o| o == output) => {
                return Ok(());
            }
            _ => return Err(ControllerError::NotExpected),
        }
        state.outputs.insert(id, output.into());
        Ok(())
    }

    /// Serve connections. `wait` bounds a long poll.
    pub fn serve(
        self: Arc<Self>,
        listener: TcpListener,
        tls: Arc<ServerConfig>,
        wait: Duration,
    ) -> io::Result<()> {
        for socket in listener.incoming() {
            let socket = match socket {
                Ok(socket) => socket,
                Err(e) => {
                    eprintln!("accept failed: {e}");
                    thread::sleep(STEP);
                    continue;
                }
            };
            if self.open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                self.open.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let controller = self.clone();
            let tls = tls.clone();
            thread::spawn(move || {
                if let Err(e) = controller.answer(socket, tls, wait) {
                    eprintln!("connection refused or lost: {e}");
                }
                controller.open.fetch_sub(1, Ordering::SeqCst);
            });
        }
        Ok(())
    }

    fn answer(&self, socket: TcpStream, tls: Arc<ServerConfig>, wait: Duration) -> io::Result<()> {
        socket.set_write_timeout(Some(IO_TIMEOUT))?;
        let connection = ServerConnection::new(tls).map_err(io::Error::other)?;
        let timed = Timed {
            socket,
            until: Instant::now() + REQUEST_DEADLINE,
        };
        let mut stream = StreamOwned::new(connection, timed);
        let request = wire::read(&mut stream)?;
        let peer = stream
            .conn
            .peer_certificates()
            .and_then(|chain| chain.first())
            .map(fingerprint)
            .unwrap_or_default();
        let Some(agent) = self.agent_of(&peer) else {
            return finish(&mut stream, "403 Forbidden", "");
        };
        let path = request
            .start
            .strip_prefix("POST ")
            .and_then(|rest| rest.strip_suffix(" HTTP/1.1"))
            .unwrap_or("");
        if path == "/poll" {
            self.doubt_unreported(&agent).map_err(io::Error::other)?;
            return self.poll(&mut stream, &peer, wait);
        }
        let Some(id) = path
            .strip_prefix("/result/")
            .and_then(|id| id.parse::<i64>().ok())
        else {
            return finish(&mut stream, "404 Not Found", "");
        };
        match self.report(&agent, id, &request.body) {
            Ok(()) => finish(&mut stream, "204 No Content", ""),
            Err(_) => finish(&mut stream, "409 Conflict", ""),
        }
    }

    fn poll(&self, stream: &mut Tls, peer: &[u8], wait: Duration) -> io::Result<()> {
        let held = self.polling.fetch_add(1, Ordering::SeqCst) < MAX_POLLS;
        let wait = if held { wait } else { Duration::ZERO };
        let outcome = self.hand_out(stream, peer, wait);
        self.polling.fetch_sub(1, Ordering::SeqCst);
        outcome
    }

    fn hand_out(&self, stream: &mut Tls, peer: &[u8], wait: Duration) -> io::Result<()> {
        let started = Instant::now();
        loop {
            if let Some(job) = self.take(peer).map_err(io::Error::other)? {
                let sent = finish(stream, "200 OK", &format!("{} {}", job.id, job.action));
                if sent.is_err() {
                    // Delivery is in doubt: never hand the job out twice.
                    let _ = self.state().store.advance(job.id, JobState::Unknown);
                }
                return sent;
            }
            if started.elapsed() >= wait {
                return finish(stream, "204 No Content", "");
            }
            thread::sleep(STEP);
        }
    }
}

/// A socket whose reads share one deadline: a timeout per read would let a
/// client hold its slot for ever by sending a byte now and then.
struct Timed {
    socket: TcpStream,
    until: Instant,
}

impl io::Read for Timed {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.socket.set_read_timeout(Some(left))?;
        io::Read::read(&mut self.socket, buffer)
    }
}

impl io::Write for Timed {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        io::Write::write(&mut self.socket, buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        io::Write::flush(&mut self.socket)
    }
}

type Tls = StreamOwned<ServerConnection, Timed>;

fn finish(stream: &mut Tls, status: &str, body: &str) -> io::Result<()> {
    wire::write(stream, &format!("HTTP/1.1 {status}"), body)?;
    stream.conn.send_close_notify();
    io::Write::flush(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_revoked_certificate_is_handed_nothing_even_mid_poll() {
        let path = std::env::temp_dir().join(format!("nidril-revoke-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let controller = Controller::new(Store::open(&path).unwrap());
        let certificate = CertificateDer::from(vec![1, 2, 3]);
        let peer = fingerprint(&certificate);
        controller.enrol(&certificate, "lab");
        let id = controller.submit("lab", "a").unwrap();
        controller.revoke("lab");
        assert!(controller.take(&peer).unwrap().is_none());
        assert_eq!(controller.job_state(id).unwrap(), JobState::Queued);
        std::fs::remove_file(&path).unwrap();
    }
}
