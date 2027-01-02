use crate::{inventory, wire};
use nidril_exec::{Action, RequestError};
use nidril_pki::{Keys, PkiError};
use rustls::{
    pki_types::{CertificateDer, ServerName},
    ClientConfig, ClientConnection, StreamOwned,
};
use std::{
    fmt, io,
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

/// Longer than any poll the controller holds open.
const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub enum AgentError {
    Io(io::Error),
    Tls(rustls::Error),
    BadName,
    BadReply,
    /// The controller answered with this HTTP status.
    Rejected(u16),
    /// The job may or may not have run: it is deliberately left unreported.
    InDoubt(i64),
    Pki(PkiError),
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "connection error: {e}"),
            Self::Tls(e) => write!(f, "TLS error: {e}"),
            Self::BadName => f.write_str("invalid controller name"),
            Self::BadReply => f.write_str("unreadable reply"),
            Self::Rejected(status) => write!(f, "controller refused: {status}"),
            Self::InDoubt(id) => write!(f, "outcome of job {id} is unknown"),
            Self::Pki(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for AgentError {}

impl From<io::Error> for AgentError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// The action is not one this agent knows how to do.
#[derive(Debug, Eq, PartialEq)]
pub struct Refused(pub String);

/// The closed list of actions. There is no shell and no free-form command.
pub fn execute(action: &str) -> Result<String, Refused> {
    match action {
        "diagnose" => Ok(format!(
            "agent={} os={} arch={}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        )),
        other => Err(Refused(other.into())),
    }
}

/// Keeps a renewed key and certificate, then says how to connect with them.
type Adopt = Box<dyn Fn(&Keys, &CertificateDer<'static>) -> io::Result<ClientConfig> + Send + Sync>;

pub struct Agent {
    address: SocketAddr,
    name: ServerName<'static>,
    tls: Mutex<Arc<ClientConfig>>,
    adopt: Option<Adopt>,
    executor: Option<PathBuf>,
    /// A verdict the controller has not acknowledged yet. Lost if the agent
    /// stops: the job then ends in doubt.
    pending: Mutex<Option<(i64, bool, String)>>,
}

impl Agent {
    pub fn new(
        address: SocketAddr,
        controller_name: &str,
        tls: ClientConfig,
    ) -> Result<Self, AgentError> {
        let name =
            ServerName::try_from(controller_name.to_string()).map_err(|_| AgentError::BadName)?;
        Ok(Self {
            address,
            name,
            tls: Mutex::new(Arc::new(tls)),
            adopt: None,
            executor: None,
            pending: Mutex::new(None),
        })
    }

    /// Hand typed actions to the executor listening on this socket. Without
    /// one, the agent only diagnoses.
    pub fn with_executor(mut self, socket: PathBuf) -> Self {
        self.executor = Some(socket);
        self
    }

    /// Renew the certificate when the controller asks. `adopt` must have the
    /// pair on disk before it returns: the old one stops working once the new
    /// one is used.
    pub fn with_renewal(
        mut self,
        adopt: impl Fn(&Keys, &CertificateDer<'static>) -> io::Result<ClientConfig>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        self.adopt = Some(Box::new(adopt));
        self
    }

    /// Whether the controller knows this agent. No work is asked for.
    pub fn is_known(&self) -> Result<bool, AgentError> {
        match self.send("/hello", "")? {
            (404, _) => Ok(true),
            (403, _) => Ok(false),
            (status, _) => Err(AgentError::Rejected(status)),
        }
    }

    /// Replace the key and certificate, if the controller finds it is time.
    pub fn renew(&self) -> Result<(), AgentError> {
        let adopt = self.adopt.as_ref().ok_or(AgentError::Rejected(205))?;
        let keys = Keys::generate().map_err(AgentError::Pki)?;
        let request = keys.signing_request().map_err(AgentError::Pki)?;
        let (status, body) = self.send("/renew", &wire::to_hex(&request))?;
        if status != 200 {
            return Err(AgentError::Rejected(status));
        }
        let certificate = CertificateDer::from(wire::from_hex(&body).ok_or(AgentError::BadReply)?);
        let tls = adopt(&keys, &certificate)?;
        *self.tls.lock().unwrap_or_else(|p| p.into_inner()) = Arc::new(tls);
        Ok(())
    }

    fn delegate(&self, id: i64, action: &str) -> Result<Result<String, String>, AgentError> {
        let refused = || Ok(Err("action refused".into()));
        let (Some(socket), Ok(action)) = (&self.executor, action.parse::<Action>()) else {
            return refused();
        };
        match nidril_exec::request(socket, &action) {
            Ok(verdict) => Ok(verdict),
            Err(e @ RequestError::NotSent(_)) => Ok(Err(e.to_string())),
            Err(RequestError::InDoubt(_)) => Err(AgentError::InDoubt(id)),
        }
    }

    /// Poll once, do the task if there is one, report it. Returns its id.
    pub fn run_once(&self) -> Result<Option<i64>, AgentError> {
        // Deliver what is owed before asking for more work.
        self.flush()?;
        let (status, body) = self.send("/poll", &inventory::collect())?;
        match status {
            204 => Ok(None),
            205 => self.renew().map(|()| None),
            200 => {
                let (id, action) = body.split_once(' ').ok_or(AgentError::BadReply)?;
                let id = id.parse().map_err(|_| AgentError::BadReply)?;
                let verdict = match execute(action) {
                    Ok(output) => Ok(output),
                    Err(_) => self.delegate(id, action)?,
                };
                *self.pending() = Some(match verdict {
                    Ok(output) => (id, true, output),
                    Err(reason) => (id, false, reason),
                });
                self.flush()?;
                Ok(Some(id))
            }
            other => Err(AgentError::Rejected(other)),
        }
    }

    fn pending(&self) -> MutexGuard<'_, Option<(i64, bool, String)>> {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn flush(&self) -> Result<(), AgentError> {
        let Some((id, ok, output)) = self.pending().clone() else {
            return Ok(());
        };
        match self.report(id, ok, &output) {
            // Refused for good: repeating it cannot help.
            Ok(()) | Err(AgentError::Rejected(409)) => {
                *self.pending() = None;
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    pub fn report(&self, id: i64, ok: bool, output: &str) -> Result<(), AgentError> {
        let verdict = if ok { "ok" } else { "failed" };
        match self.send(&format!("/result/{id}"), &format!("{verdict}\n{output}"))? {
            (204, _) => Ok(()),
            (status, _) => Err(AgentError::Rejected(status)),
        }
    }

    fn send(&self, path: &str, body: &str) -> Result<(u16, String), AgentError> {
        let tls = self.tls.lock().unwrap_or_else(|p| p.into_inner()).clone();
        exchange(self.address, &self.name, tls, path, body, wire::MAX_BODY)
    }
}

/// One request on one connection; the reply is at most `max` bytes of text.
pub(crate) fn exchange(
    address: SocketAddr,
    name: &ServerName<'static>,
    tls: Arc<ClientConfig>,
    path: &str,
    body: &str,
    max: usize,
) -> Result<(u16, String), AgentError> {
    let socket = TcpStream::connect_timeout(&address, TIMEOUT)?;
    socket.set_read_timeout(Some(TIMEOUT))?;
    socket.set_write_timeout(Some(TIMEOUT))?;
    let connection = ClientConnection::new(tls, name.clone()).map_err(AgentError::Tls)?;
    let mut stream = StreamOwned::new(connection, socket);
    wire::write(&mut stream, &format!("POST {path} HTTP/1.1"), body)?;
    let reply = wire::read_at_most(&mut stream, max)?;
    let status = reply
        .start
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or(AgentError::BadReply)?;
    Ok((status, reply.body))
}
