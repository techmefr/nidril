//! Ask the web server what it is really serving.

use crate::{build, config::Config, config::Probe};
use std::{
    io::{Read, Write},
    net::TcpStream,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_REPLY: u64 = 64 * 1024;
const TRIES: u32 = 5;

#[derive(Debug, Eq, PartialEq)]
pub enum Served {
    Release,
    /// The server answered, but not with this release.
    Other,
    /// Nobody answered: nothing can be said about the release.
    Unreachable,
}

/// The status and body of `GET path`, if the server answers at all.
fn get(config: &Config, path: &str) -> Option<(bool, String)> {
    let mut stream = TcpStream::connect_timeout(&config.check, TIMEOUT).ok()?;
    stream.set_read_timeout(Some(TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(TIMEOUT)).ok()?;
    let request = format!(
        "GET {path} HTTP/1.0\r\nHost: {}\r\nConnection: close\r\n\r\n",
        config.check_host
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut reply = Vec::new();
    stream.take(MAX_REPLY).read_to_end(&mut reply).ok()?;
    let reply = String::from_utf8_lossy(&reply);
    let (head, body) = reply.split_once("\r\n\r\n")?;
    let status = head.split_whitespace().nth(1)?;
    Some((status == "200", body.to_string()))
}

/// Whether the server answers with exactly this release: an older one that
/// still says 200 is not a success.
pub fn serves(config: &Config, release: &str) -> Served {
    let file = format!("/{}", crate::RELEASE_FILE);
    let mut seen = Served::Unreachable;
    for attempt in 0..TRIES {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(200));
        }
        let Some((ok, body)) = get(config, &file) else {
            continue;
        };
        if ok && body.trim() == release && get(config, "/").is_some_and(|(ok, _)| ok) {
            return Served::Release;
        }
        seen = Served::Other;
    }
    seen
}

fn passes(config: &Config, probe: &Probe) -> bool {
    let limit = Duration::from_secs(config.probe_seconds.max(1));
    match probe {
        Probe::Tcp { address } => TcpStream::connect_timeout(address, limit).is_ok(),
        Probe::Http { path } => {
            // A path with a line break would add headers to the request.
            !path.contains(['\r', '\n', ' ']) && get(config, path).is_some_and(|(ok, _)| ok)
        }
        Probe::Command { run } => {
            let mut command = Command::new(&run[0]);
            command
                .args(&run[1..])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            matches!(build::bounded(&mut command, limit), Ok(Some(status)) if status.success())
        }
    }
}

/// The position, from one, of the first probe that fails.
pub fn failing(config: &Config, probes: &[Probe]) -> Option<usize> {
    let failed = probes.iter().position(|probe| !passes(config, probe));
    failed.map(|at| at + 1)
}
