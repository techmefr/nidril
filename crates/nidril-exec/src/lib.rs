//! The acting side of an agent: a separate process on a Unix socket that only
//! knows a closed list of typed actions on declared applications. No shell, no
//! path and no free-form command ever crosses the socket.

use std::{
    collections::BTreeMap,
    fmt, fs,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    str::FromStr,
    time::Duration,
};

const MAX_REQUEST: u64 = 128;
const MAX_REPLY: u64 = 4 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    Status(String),
    Rollback(String),
}

#[derive(Debug, Eq, PartialEq)]
pub struct Refused;

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("action refused")
    }
}
impl std::error::Error for Refused {}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl FromStr for Action {
    type Err = Refused;

    fn from_str(text: &str) -> Result<Self, Refused> {
        let (verb, name) = text.split_once(' ').ok_or(Refused)?;
        if !is_name(name) {
            return Err(Refused);
        }
        match verb {
            "status" => Ok(Self::Status(name.into())),
            "rollback" => Ok(Self::Rollback(name.into())),
            _ => Err(Refused),
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Status(name) => write!(f, "status {name}"),
            Self::Rollback(name) => write!(f, "rollback {name}"),
        }
    }
}

/// The applications this host accepts to act on, and where each one lives.
pub struct Executor {
    applications: BTreeMap<String, PathBuf>,
}

impl Executor {
    pub fn new<I>(applications: I) -> Result<Self, Refused>
    where
        I: IntoIterator<Item = (String, PathBuf)>,
    {
        let applications: BTreeMap<_, _> = applications.into_iter().collect();
        let valid = applications
            .iter()
            .all(|(name, root)| is_name(name) && root.is_absolute());
        valid.then_some(Self { applications }).ok_or(Refused)
    }

    pub fn execute(&self, action: &Action) -> Result<String, String> {
        let (Action::Status(name) | Action::Rollback(name)) = action;
        let root = self
            .applications
            .get(name)
            .ok_or_else(|| "unknown application".to_string())?;
        let status = match action {
            Action::Status(_) => nidril_static::status(root),
            Action::Rollback(_) => nidril_static::rollback(root),
        }
        .map_err(|e| e.to_string())?;
        let text =
            |r: Option<nidril_core::Revision>| r.map_or_else(|| "none".into(), |r| r.to_string());
        Ok(format!(
            "current={} previous={}",
            text(status.current),
            text(status.previous)
        ))
    }

    fn answer(&self, mut stream: UnixStream) -> io::Result<()> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let mut line = String::new();
        BufReader::new((&stream).take(MAX_REQUEST)).read_line(&mut line)?;
        let outcome = match line.strip_suffix('\n').map(Action::from_str) {
            Some(Ok(action)) => self.execute(&action),
            _ => Err(Refused.to_string()),
        };
        let reply = match outcome {
            Ok(output) => format!("ok\n{output}"),
            Err(reason) => format!("failed\n{reason}"),
        };
        stream.write_all(reply.as_bytes())
    }

    /// One request at a time, so two mutations never overlap on this host.
    pub fn serve(&self, listener: UnixListener) -> io::Result<()> {
        for stream in listener.incoming() {
            if let Err(e) = self.answer(stream?) {
                eprintln!("request lost: {e}");
            }
        }
        Ok(())
    }
}

/// Create the socket, reachable by its owner and group only. An existing file
/// is never replaced.
pub fn bind(path: &Path) -> io::Result<UnixListener> {
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o660))?;
    Ok(listener)
}

#[derive(Debug)]
pub enum RequestError {
    /// The executor was never reached: nothing was done.
    NotSent(io::Error),
    /// The request left but no readable answer came back: it may have run.
    InDoubt(io::Error),
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSent(e) => write!(f, "executor unreachable: {e}"),
            Self::InDoubt(e) => write!(f, "executor answer lost: {e}"),
        }
    }
}
impl std::error::Error for RequestError {}

/// Ask the executor. The inner result is its verdict.
pub fn request(socket: &Path, action: &Action) -> Result<Result<String, String>, RequestError> {
    let mut stream = UnixStream::connect(socket).map_err(RequestError::NotSent)?;
    let exchange = |stream: &mut UnixStream| -> io::Result<String> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        stream.write_all(format!("{action}\n").as_bytes())?;
        let mut reply = String::new();
        stream.take(MAX_REPLY).read_to_string(&mut reply)?;
        Ok(reply)
    };
    let reply = exchange(&mut stream).map_err(RequestError::InDoubt)?;
    match reply.split_once('\n') {
        Some(("ok", output)) => Ok(Ok(output.into())),
        Some(("failed", reason)) => Ok(Err(reason.into())),
        _ => Err(RequestError::InDoubt(io::ErrorKind::InvalidData.into())),
    }
}
