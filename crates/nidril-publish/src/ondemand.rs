//! The domains the customers of an application bring. The first visit asks for
//! a certificate, once the application itself said that it knows the domain: a
//! domain it refuses never reaches the authority.

use crate::Outcome;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    os::unix::{fs::PermissionsExt, net::UnixDatagram},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender},
        Arc, Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HEAD: u64 = 16 * 1024;
const MAX_MESSAGE: usize = 4096;
/// What waits behind the one being asked for.
const MOST_WAITING: usize = 32;
/// What is remembered of the domains that did not get through.
const MOST_KEPT: usize = 200;
/// What is told of them, the last ones.
const MOST_TOLD: usize = 15;
const MOST_SERVED_TOLD: usize = 30;
const MOST_ORDERS: usize = 20;
const HOUR: u64 = 3600;
const REFUSED_FOR: u64 = 600;
const UNKNOWN_FOR: u64 = 30;
const FAILED_FOR: u64 = HOUR;
const LOOK_EVERY: Duration = Duration::from_secs(12 * HOUR);
const ORDER: Duration = Duration::from_secs(240);
const MISSING: &str = "cannot load certificate \"";
const ENDING: &str = ".pem";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub listen: SocketAddr,
    /// Where nginx says which certificate it did not find.
    pub missing: PathBuf,
    pub application: String,
    /// Asked with `?domain=`: 2xx for yes, 3xx or 4xx for no.
    pub check: Check,
    /// One file for each domain, its certificate and its key.
    pub served: PathBuf,
    pub status: PathBuf,
    pub most: usize,
    /// Given the domain, leaves its file in `served`, made again when it is time.
    pub obtain: PathBuf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub at: SocketAddr,
    pub host: String,
    pub path: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Standing {
    Served,
    Preparing,
    Refused,
    /// The application did not answer, or the authority did not agree.
    Failed,
}

impl Standing {
    fn name(self) -> &'static str {
        match self {
            Self::Served => "served",
            Self::Preparing => "preparing",
            Self::Refused => "refused",
            Self::Failed => "failed",
        }
    }
}

struct Known {
    standing: Standing,
    at: u64,
    until: u64,
}

pub struct Domains {
    settings: Settings,
    known: Mutex<BTreeMap<String, Known>>,
    queue: SyncSender<String>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// A name of the public network, in the form it has in a request. An address is not one.
#[must_use]
pub fn is_domain(text: &str) -> bool {
    let is_label = |label: &str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    text.len() <= 253
        && text.contains('.')
        && text.split('.').all(is_label)
        && !text
            .rsplit('.')
            .next()
            .is_some_and(|last| last.bytes().all(|b| b.is_ascii_digit()))
}

/// The domain nginx had no certificate for, in what it says of it.
#[must_use]
pub fn missing<'a>(message: &'a str, served: &Path) -> Option<&'a str> {
    let (_, rest) = message.split_once(MISSING)?;
    let (file, _) = rest.split_once('"')?;
    let name = file.strip_prefix(served.to_str()?)?.strip_prefix('/')?;
    name.strip_suffix(ENDING).filter(|name| is_domain(name))
}

impl Check {
    /// Whether the application knows this domain.
    ///
    /// # Errors
    /// When it did not say.
    fn ask(&self, domain: &str) -> Outcome<bool> {
        let mut stream = TcpStream::connect_timeout(&self.at, TIMEOUT)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        write!(
            stream,
            "GET {}?domain={domain} HTTP/1.1\r\nHost: {}\r\nX-Forwarded-Proto: https\r\nConnection: close\r\n\r\n",
            self.path, self.host
        )?;
        let mut line = String::new();
        BufReader::new(stream.take(MAX_HEAD)).read_line(&mut line)?;
        let status = line.split(' ').nth(1).and_then(|code| code.parse().ok());
        match status {
            Some(200..=299) => Ok(true),
            Some(300..=499) => Ok(false),
            _ => Err("the application did not say whether it knows this domain".into()),
        }
    }
}

impl Domains {
    /// # Errors
    /// When the state cannot be written.
    pub fn new(settings: Settings) -> Outcome<(Self, Receiver<String>)> {
        let (queue, waiting) = sync_channel(MOST_WAITING);
        let domains = Self {
            settings,
            known: Mutex::default(),
            queue,
        };
        domains.tell()?;
        Ok((domains, waiting))
    }

    fn file(&self, domain: &str) -> PathBuf {
        self.settings.served.join(format!("{domain}{ENDING}"))
    }

    fn served(&self) -> Outcome<Vec<(String, u64)>> {
        let mut served = Vec::new();
        for entry in fs::read_dir(&self.settings.served)? {
            let entry = entry?;
            let name = entry.file_name().into_string().unwrap_or_default();
            let Some(domain) = name.strip_suffix(ENDING).filter(|name| is_domain(name)) else {
                continue;
            };
            let made = entry.metadata()?.modified()?.duration_since(UNIX_EPOCH)?;
            served.push((domain.to_string(), made.as_secs()));
        }
        served.sort();
        Ok(served)
    }

    /// Where a domain stands. One never seen is put in the queue.
    pub fn look(&self, domain: &str, now: u64) -> Standing {
        if !is_domain(domain) {
            return Standing::Refused;
        }
        if self.file(domain).is_file() {
            return Standing::Served;
        }
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(one) = known.get(domain).filter(|one| now < one.until) {
            return one.standing;
        }
        // Full: whoever comes again asks again.
        if self.queue.try_send(domain.to_string()).is_ok() {
            let waiting = Known {
                standing: Standing::Preparing,
                at: now,
                until: u64::MAX,
            };
            known.insert(domain.to_string(), waiting);
        }
        Standing::Preparing
    }

    fn keep(&self, domain: &str, standing: Standing, seconds: u64) -> Outcome<()> {
        let now = now();
        {
            let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
            known.remove(domain);
            if standing != Standing::Served {
                let until = now + seconds;
                known.insert(
                    domain.to_string(),
                    Known {
                        standing,
                        at: now,
                        until,
                    },
                );
            }
            while known.len() > MOST_KEPT {
                let ended = known.iter().filter(|(_, one)| one.until != u64::MAX);
                let Some(oldest) = ended.min_by_key(|(_, one)| one.at) else {
                    break;
                };
                let oldest = oldest.0.clone();
                known.remove(&oldest);
            }
        }
        self.tell()
    }

    fn tell(&self) -> Outcome<()> {
        let served = self.served()?;
        let mut text = format!(
            "application={}\nmost={}\nserved={}\n",
            self.settings.application,
            self.settings.most,
            served.len()
        );
        for (domain, at) in served.iter().take(MOST_SERVED_TOLD) {
            text += &format!("domain {domain} {} {at}\n", Standing::Served.name());
        }
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let mut others: Vec<_> = known.iter().collect();
        others.sort_by_key(|(_, one)| std::cmp::Reverse(one.at));
        for (domain, one) in others.into_iter().take(MOST_TOLD) {
            text += &format!("domain {domain} {} {}\n", one.standing.name(), one.at);
        }
        let next = self.settings.status.with_extension("next");
        fs::write(&next, text)?;
        Ok(fs::rename(&next, &self.settings.status)?)
    }

    fn obtain(&self, domain: &str) -> Outcome<bool> {
        let mut child = Command::new(&self.settings.obtain)
            .arg(domain)
            .stdin(Stdio::null())
            .spawn()?;
        let end = Instant::now() + ORDER;
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(status.success() && self.file(domain).is_file());
            }
            if Instant::now() > end {
                child.kill()?;
                child.wait()?;
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(200));
        }
    }

    /// Ask the application, then the authority if it agreed.
    fn settle(&self, domain: &str, orders: &mut VecDeque<u64>) -> Outcome<()> {
        let now = now();
        while orders.front().is_some_and(|at| at + HOUR <= now) {
            orders.pop_front();
        }
        let (standing, seconds) = match self.settings.check.ask(domain) {
            Ok(false) => (Standing::Refused, REFUSED_FOR),
            Err(e) => {
                eprintln!("{domain}: {e}");
                (Standing::Failed, UNKNOWN_FOR)
            }
            Ok(true) if self.served()?.len() >= self.settings.most => {
                eprintln!("{domain}: this host has as many domains as it may");
                (Standing::Failed, REFUSED_FOR)
            }
            Ok(true) if orders.len() >= MOST_ORDERS => {
                eprintln!("{domain}: enough certificates were asked for in an hour");
                (Standing::Failed, REFUSED_FOR)
            }
            Ok(true) => {
                orders.push_back(now);
                if self.obtain(domain).unwrap_or(false) {
                    (Standing::Served, 0)
                } else {
                    eprintln!("{domain}: no certificate was given");
                    (Standing::Failed, FAILED_FOR)
                }
            }
        };
        self.keep(domain, standing, seconds)
    }

    /// Those the application no longer knows are dropped, the others kept in time.
    ///
    /// # Errors
    /// When the state cannot be read or written.
    pub fn review(&self) -> Outcome<()> {
        for (domain, _) in self.served()? {
            match self.settings.check.ask(&domain) {
                Ok(true) => {
                    if !self.obtain(&domain).unwrap_or(false) {
                        eprintln!("{domain}: its certificate could not be looked at");
                    }
                }
                Ok(false) => fs::remove_file(self.file(&domain))?,
                // It may be starting: nothing is taken from its customers.
                Err(e) => eprintln!("{domain}: {e}"),
            }
        }
        self.tell()
    }

    /// One at a time, until nobody asks any more.
    pub fn work(&self, waiting: &Receiver<String>) {
        let mut orders = VecDeque::new();
        let mut next = Instant::now() + LOOK_EVERY;
        loop {
            let left = next.saturating_duration_since(Instant::now());
            let ended = match waiting.recv_timeout(left) {
                Ok(domain) => self.settle(&domain, &mut orders),
                Err(RecvTimeoutError::Timeout) => {
                    next = Instant::now() + LOOK_EVERY;
                    self.review()
                }
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if let Err(e) = ended {
                eprintln!("domains: {e}");
            }
        }
    }
}

/// The path and the host of a request, once its head came.
fn asked(stream: &TcpStream) -> io::Result<(String, String)> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let mut reader = BufReader::new(stream.take(MAX_HEAD));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let path = line.split(' ').nth(1).ok_or_else(bad)?.to_string();
    let mut host = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Err(bad());
        }
        if line == "\r\n" {
            return Ok((path, host));
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("host") {
                host = value.trim().to_ascii_lowercase();
            }
        }
    }
}

fn is_plain_path(path: &str) -> bool {
    path.starts_with('/') && path.bytes().all(|b| b.is_ascii_graphic())
}

fn answer(domains: &Domains, mut stream: TcpStream) -> Outcome<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let (path, host) = asked(&stream)?;
    let standing = domains.look(&host, now());
    let (status, more, text) = match standing {
        Standing::Served if is_plain_path(&path) => (
            "308 Permanent Redirect",
            format!("Location: https://{host}{path}\r\n"),
            "",
        ),
        Standing::Preparing => (
            "503 Service Unavailable",
            "Retry-After: 5\r\nRefresh: 5\r\n".into(),
            "This address is being prepared. The page comes back by itself in a few seconds.\n",
        ),
        Standing::Failed => (
            "503 Service Unavailable",
            "Retry-After: 600\r\n".into(),
            "This address is not ready yet.\n",
        ),
        _ => (
            "404 Not Found",
            String::new(),
            "Nothing is served at this address.\n",
        ),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\n{more}Content-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    )?;
    Ok(())
}

/// Hear which domains are visited, until stopped.
///
/// # Errors
/// When the settings cannot be read, or an address not taken.
pub fn serve_domains(settings: &Path) -> Outcome<()> {
    let settings: Settings = serde_json::from_slice(&fs::read(settings)?)?;
    let listener = TcpListener::bind(settings.listen)?;
    let _ = fs::remove_file(&settings.missing);
    let told = UnixDatagram::bind(&settings.missing)?;
    // Whoever writes here only makes the application be asked about a name.
    fs::set_permissions(&settings.missing, fs::Permissions::from_mode(0o666))?;
    let (domains, waiting) = Domains::new(settings)?;
    let domains = Arc::new(domains);
    let worker = domains.clone();
    thread::spawn(move || worker.work(&waiting));
    let hearing = domains.clone();
    thread::spawn(move || {
        let mut message = [0; MAX_MESSAGE];
        while let Ok(length) = told.recv(&mut message) {
            let text = String::from_utf8_lossy(&message[..length]);
            if let Some(domain) = missing(&text, &hearing.settings.served) {
                hearing.look(domain, now());
            }
        }
    });
    for stream in listener.incoming() {
        let domains = domains.clone();
        thread::spawn(move || {
            if stream.is_ok_and(|stream| answer(&domains, stream).is_err()) {
                eprintln!("a request was not understood");
            }
        });
    }
    Ok(())
}
