//! Tasks that run elsewhere say that they went well by calling an address of
//! their own. What matters is the one that stops calling: when each is due is
//! written down, for whoever raises the alerts.

use crate::{digest, Outcome};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HEAD: u64 = 8 * 1024;
const STATUS: &str = "status";
/// A task is never exactly on time: a tenth more, five minutes at least.
const LEAST_GRACE: u64 = 300;
const GRACE_SHARE: u64 = 10;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expected {
    /// Of the secret that ends its address, which is kept nowhere.
    digest: String,
    seconds: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    listen: SocketAddr,
    address: String,
    signals: BTreeMap<String, Expected>,
}

#[derive(Clone)]
struct Heard {
    last: Option<u64>,
    is_failed: bool,
    due: u64,
}

pub struct Signals {
    address: String,
    expected: BTreeMap<String, Expected>,
    file: PathBuf,
    heard: Mutex<BTreeMap<String, Heard>>,
}

fn grace(seconds: u64) -> u64 {
    LEAST_GRACE.max(seconds / GRACE_SHARE)
}

fn known(text: &str) -> BTreeMap<String, Heard> {
    let lines = text.lines().map(|line| line.split(' ').collect::<Vec<_>>());
    lines
        .filter_map(|words| match words[..] {
            ["signal", name, _, last, state, due] => Some((
                name.to_string(),
                Heard {
                    last: last.parse().ok(),
                    is_failed: state == "failed",
                    due: due.parse().ok()?,
                },
            )),
            _ => None,
        })
        .collect()
}

impl Signals {
    /// # Errors
    /// When the state cannot be written.
    pub fn new(
        address: &str,
        expected: BTreeMap<String, Expected>,
        directory: &Path,
        now: u64,
    ) -> Outcome<Self> {
        let file = directory.join(STATUS);
        let before = known(&fs::read_to_string(&file).unwrap_or_default());
        let heard = expected
            .iter()
            .map(|(name, one)| {
                let was = before.get(name);
                let last = was.and_then(|one| one.last);
                let planned = match was {
                    Some(one) if last.is_none() => one.due,
                    _ => last.unwrap_or(now) + one.seconds + grace(one.seconds),
                };
                let heard = Heard {
                    last,
                    is_failed: was.is_some_and(|one| one.is_failed),
                    // Nobody could call while this was stopped: they get a little time.
                    due: planned.max(now + LEAST_GRACE),
                };
                (name.clone(), heard)
            })
            .collect();
        let signals = Self {
            address: address.into(),
            expected,
            file,
            heard: Mutex::new(heard),
        };
        signals.write(&signals.heard.lock().unwrap_or_else(PoisonError::into_inner))?;
        Ok(signals)
    }

    fn write(&self, heard: &BTreeMap<String, Heard>) -> Outcome<()> {
        let lines: String = heard
            .iter()
            .filter_map(|(name, one)| {
                let seconds = self.expected.get(name)?.seconds;
                let last = one.last.map_or("-".into(), |at| at.to_string());
                let state = if one.is_failed { "failed" } else { "ok" };
                Some(format!(
                    "signal {name} {seconds} {last} {state} {}\n",
                    one.due
                ))
            })
            .collect();
        let next = self.file.with_extension("next");
        fs::write(&next, format!("address={}\n{lines}", self.address))?;
        Ok(fs::rename(&next, &self.file)?)
    }

    /// `/<name>/<secret>`, or `/<name>/<secret>/failed`. Whether it is known.
    ///
    /// # Errors
    /// When it could not be written down: the caller must not believe it was heard.
    pub fn hear(&self, path: &str, now: u64) -> Outcome<bool> {
        let words: Vec<&str> = path.split('/').collect();
        let (name, secret, is_failed) = match words[..] {
            ["", name, secret] => (name, secret, false),
            ["", name, secret, "failed"] => (name, secret, true),
            _ => return Ok(false),
        };
        let Some(one) = self.expected.get(name) else {
            return Ok(false);
        };
        let given = digest(secret.as_bytes());
        if aws_lc_rs::constant_time::verify_slices_are_equal(
            given.as_bytes(),
            one.digest.as_bytes(),
        )
        .is_err()
        {
            return Ok(false);
        }
        let mut heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        let mut next = heard.clone();
        next.insert(
            name.into(),
            Heard {
                last: Some(now),
                is_failed,
                due: now + one.seconds + grace(one.seconds),
            },
        );
        self.write(&next)?;
        *heard = next;
        Ok(true)
    }
}

fn asked(stream: &TcpStream) -> io::Result<String> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let mut reader = BufReader::new(stream.take(MAX_HEAD));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let words: Vec<&str> = line.split(' ').collect();
    let path = match words[..] {
        ["GET" | "POST" | "HEAD", path, _] => path.to_string(),
        _ => return Err(bad()),
    };
    // Answered once the rest of the head came: a caller cut short sees an error.
    while line != "\r\n" {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Err(bad());
        }
    }
    Ok(path)
}

fn answer(signals: &Signals, mut stream: TcpStream) -> Outcome<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let path = asked(&stream)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let status = match signals.hear(&path, now) {
        Ok(true) => "204 No Content",
        Ok(false) => "404 Not Found",
        Err(e) => {
            eprintln!("signal not written: {e}");
            "503 Service Unavailable"
        }
    };
    let length = if status.starts_with("204") {
        ""
    } else {
        "Content-Length: 0\r\n"
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\n{length}Connection: close\r\n\r\n"
    )?;
    Ok(())
}

/// Receive signals until stopped.
///
/// # Errors
/// When the settings cannot be read, or the address not taken.
pub fn serve_signals(settings: &Path, directory: &Path) -> Outcome<()> {
    let settings: Settings = serde_json::from_slice(&fs::read(settings)?)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let signals = Signals::new(&settings.address, settings.signals, directory, now)?;
    let signals = Arc::new(signals);
    for stream in TcpListener::bind(settings.listen)?.incoming() {
        let signals = signals.clone();
        thread::spawn(move || {
            // What a caller sends is never written in the journal: it may be a secret.
            if stream.is_ok_and(|stream| answer(&signals, stream).is_err()) {
                eprintln!("a call was not understood");
            }
        });
    }
    Ok(())
}
