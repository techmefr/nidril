use crate::wire;
use aws_lc_rs::digest::{digest, SHA256};
use nidril_core::job::JobState;
use nidril_store::{Store, StoreError};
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
const IO_TIMEOUT: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub enum ControllerError {
    Store(StoreError),
    /// The job does not belong to the agent reporting on it.
    NotYours,
    UnknownAction,
}

impl fmt::Display for ControllerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(e) => e.fmt(f),
            Self::NotYours => f.write_str("job belongs to another agent"),
            Self::UnknownAction => f.write_str("unknown action"),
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
        let submission = state.store.submit_action(agent, key, action)?;
        let id = submission.job.id;
        if submission.created {
            state.store.advance(id, JobState::Planned)?;
            state.store.advance(id, JobState::Queued)?;
        }
        Ok(id)
    }

    pub fn job_state(&self, id: i64) -> Result<JobState, ControllerError> {
        Ok(self.state().store.job(id)?.state)
    }

    pub fn output(&self, id: i64) -> Option<String> {
        self.state().outputs.get(&id).cloned()
    }

    fn agent_of(&self, certificate: Option<&CertificateDer<'_>>) -> Option<String> {
        let certificate = certificate?;
        self.state().agents.get(&fingerprint(certificate)).cloned()
    }

    fn take(&self, agent: &str) -> Result<Option<(i64, String)>, ControllerError> {
        let mut state = self.state();
        let Some(job) = state.store.next_queued(agent)? else {
            return Ok(None);
        };
        match state.store.advance(job.id, JobState::Running) {
            Ok(job) => Ok(Some((job.id, job.action))),
            Err(StoreError::TargetBusy(_)) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn report(&self, agent: &str, id: i64, body: &str) -> Result<(), ControllerError> {
        let mut state = self.state();
        if state.store.job(id)?.target != agent {
            return Err(ControllerError::NotYours);
        }
        let (verdict, output) = body.split_once('\n').unwrap_or((body, ""));
        let next = if verdict == "ok" {
            JobState::Succeeded
        } else {
            JobState::Failed
        };
        state.store.advance(id, next)?;
        state.outputs.insert(id, output.into());
        Ok(())
    }

    /// Accept connections until the listener fails. `wait` bounds a long poll.
    pub fn serve(
        self: Arc<Self>,
        listener: TcpListener,
        tls: Arc<ServerConfig>,
        wait: Duration,
    ) -> io::Result<()> {
        for socket in listener.incoming() {
            let socket = socket?;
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
        socket.set_read_timeout(Some(IO_TIMEOUT))?;
        socket.set_write_timeout(Some(IO_TIMEOUT))?;
        let connection = ServerConnection::new(tls).map_err(io::Error::other)?;
        let mut stream = StreamOwned::new(connection, socket);
        let request = wire::read(&mut stream)?;
        let peer = stream
            .conn
            .peer_certificates()
            .and_then(|chain| chain.first());
        let Some(agent) = self.agent_of(peer) else {
            return finish(&mut stream, "403 Forbidden", "");
        };
        let path = request
            .start
            .strip_prefix("POST ")
            .and_then(|rest| rest.strip_suffix(" HTTP/1.1"))
            .unwrap_or("");
        if path == "/poll" {
            return self.poll(&mut stream, &agent, wait);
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

    fn poll(&self, stream: &mut Tls, agent: &str, wait: Duration) -> io::Result<()> {
        let started = Instant::now();
        loop {
            if let Some((id, action)) = self.take(agent).map_err(io::Error::other)? {
                let sent = finish(stream, "200 OK", &format!("{id} {action}"));
                if sent.is_err() {
                    // Delivery is in doubt: never hand the job out twice.
                    let _ = self.state().store.advance(id, JobState::Unknown);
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

type Tls = StreamOwned<ServerConnection, TcpStream>;

fn finish(stream: &mut Tls, status: &str, body: &str) -> io::Result<()> {
    wire::write(stream, &format!("HTTP/1.1 {status}"), body)?;
    stream.conn.send_close_notify();
    io::Write::flush(stream)
}
