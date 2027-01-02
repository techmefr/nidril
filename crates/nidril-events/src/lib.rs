//! What happens on a host, told to whoever asked: publications, scripts and
//! alerts. It watches what others wrote; nothing waits for it.

pub mod signature;
pub mod sources;

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

/// How long after each failure it is tried again, in seconds.
pub const PAUSES: [u64; 5] = [60, 300, 1800, 7200, 21600];
const MOST_KEPT: usize = 300;
const MOST_TOLD: usize = 25;
const MOST_RESENT: u32 = 5;
const VERSION: u32 = 1;

pub const KINDS: [&str; 6] = [
    "publication.succeeded",
    "publication.failed",
    "script.succeeded",
    "script.failed",
    "alert.opened",
    "alert.over",
];
const HELLO: &str = "nidril.hello";

#[derive(Clone, Debug, Deserialize)]
pub struct Config {
    pub host: String,
    pub receivers: Vec<Declared>,
    /// The publications of each application, by name.
    pub publications: BTreeMap<String, PathBuf>,
    pub scripts: PathBuf,
    pub alerts: PathBuf,
    /// Where the console leaves the address and the secret it was given.
    pub channel: PathBuf,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Declared {
    pub name: String,
    pub url: String,
    pub secret: Option<PathBuf>,
    /// Empty: all of them.
    pub kinds: Vec<String>,
}

pub struct Receiver {
    pub name: String,
    pub url: String,
    pub key: Option<Vec<u8>>,
    pub kinds: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Waiting,
    Sent,
    Failed,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Delivery {
    pub id: String,
    /// The same for each receiver, and when it is sent again.
    pub event: String,
    pub receiver: String,
    pub kind: String,
    pub subject: String,
    pub body: String,
    pub state: State,
    pub attempts: u32,
    pub resent: u32,
    pub due: u64,
    pub at: u64,
    pub code: Option<u16>,
}

#[derive(Default, Deserialize, Serialize)]
pub struct Book {
    pub deliveries: Vec<Delivery>,
    /// What was already there, source by source.
    known: BTreeMap<String, BTreeSet<String>>,
    channel: Option<String>,
    last: BTreeMap<String, u64>,
    count: u64,
}

pub struct Event {
    pub kind: &'static str,
    pub subject: String,
    pub at: u64,
    pub data: serde_json::Value,
}

fn is_address(text: &str) -> bool {
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"));
    rest.is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .bytes()
                .all(|b| b.is_ascii_graphic() && !b"\"'\\`<>{}|^".contains(&b))
    })
}

fn digest(text: &str) -> String {
    let sum = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, text.as_bytes());
    sum.as_ref()
        .iter()
        .take(6)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The receivers of the configuration, then the one given from the console.
/// One whose secret cannot be read is an error: unsigned is not the same.
pub fn receivers(config: &Config) -> (Vec<Receiver>, Vec<String>) {
    let (mut kept, mut wrong) = (Vec::new(), Vec::new());
    for one in &config.receivers {
        let key = match &one.secret {
            None => Ok(None),
            Some(path) => fs::read_to_string(path)
                .ok()
                .and_then(|secret| signature::key(&secret))
                .map(Some)
                .ok_or(()),
        };
        match key {
            Ok(key) if is_address(&one.url) => kept.push(Receiver {
                name: one.name.clone(),
                url: one.url.clone(),
                key,
                kinds: one.kinds.clone(),
            }),
            _ => wrong.push(one.name.clone()),
        }
    }
    let given = fs::read_to_string(&config.channel).unwrap_or_default();
    let value = |name: &str| {
        given
            .lines()
            .rev()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
            .filter(|value| !value.is_empty())
    };
    if let Some(url) = value("URL") {
        let key = value("SECRET").and_then(signature::key);
        if is_address(url) && key.is_some() {
            kept.push(Receiver {
                name: "console".into(),
                url: url.into(),
                key,
                kinds: Vec::new(),
            });
        } else {
            wrong.push("console".into());
        }
    }
    (kept, wrong)
}

impl Book {
    /// A book that cannot be read is not replaced by an empty one.
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::from),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let next = path.with_extension("next");
        fs::write(&next, serde_json::to_vec(self)?)?;
        fs::rename(next, path)
    }

    /// What is new in a source since the last look, and what left it. Two lines
    /// with the same key are the same thing. The first look tells nothing.
    pub fn fresh(
        &mut self,
        source: &str,
        now: BTreeSet<String>,
        key: fn(&str) -> &str,
    ) -> (Vec<String>, Vec<String>) {
        let Some(before) = self.known.insert(source.into(), now.clone()) else {
            return (Vec::new(), Vec::new());
        };
        let beyond = |these: &BTreeSet<String>, those: &BTreeSet<String>| {
            let known: BTreeSet<&str> = those.iter().map(|line| key(line)).collect();
            let apart = these.iter().filter(|line| !known.contains(key(line)));
            apart.cloned().collect()
        };
        (beyond(&now, &before), beyond(&before, &now))
    }

    pub fn tell(&mut self, host: &str, event: &Event, receivers: &[Receiver], now: u64) {
        self.count += 1;
        let id = digest(&format!("{host} {} {now}", self.count));
        let body = serde_json::json!({
            "version": VERSION, "type": event.kind, "timestamp": event.at,
            "host": host, "subject": event.subject, "data": event.data,
        })
        .to_string();
        for one in receivers {
            let is_asked = one.kinds.is_empty() || one.kinds.iter().any(|kind| kind == event.kind);
            if !is_asked && event.kind != HELLO {
                continue;
            }
            self.deliveries.push(Delivery {
                id: digest(&format!("{id} {}", one.name)),
                event: format!("evt_{id}"),
                receiver: one.name.clone(),
                kind: event.kind.into(),
                subject: event.subject.clone(),
                body: body.clone(),
                state: State::Waiting,
                attempts: 0,
                resent: 0,
                due: now,
                at: now,
                code: None,
            });
        }
        let extra = self.deliveries.len().saturating_sub(MOST_KEPT);
        self.deliveries.drain(..extra);
    }

    /// An address just given from the console receives a first event at once.
    pub fn greet(&mut self, host: &str, receivers: &[Receiver], now: u64) {
        let console = receivers.iter().position(|one| one.name == "console");
        let mark = console.map(|at| digest(&receivers[at].url));
        if mark.is_some() && mark != self.channel {
            let hello = Event {
                kind: HELLO,
                subject: host.into(),
                at: now,
                data: serde_json::json!({}),
            };
            let only = console.map_or(&[][..], |at| &receivers[at..=at]);
            self.tell(host, &hello, only, now);
        }
        self.channel = mark;
    }

    /// Ask again for one that ended. Each may be a few times only.
    pub fn resend(&mut self, id: &str, now: u64) -> Result<String, &'static str> {
        let one = self
            .deliveries
            .iter_mut()
            .find(|one| one.id == id)
            .ok_or("it is not kept any more")?;
        if one.state == State::Waiting {
            return Err("it is already waiting");
        }
        if one.resent >= MOST_RESENT {
            return Err("it was sent again too many times");
        }
        one.resent += 1;
        (one.state, one.attempts, one.due) = (State::Waiting, 0, now);
        Ok(format!("{} goes to {} again", one.kind, one.receiver))
    }

    /// Send what is due, in order. A receiver that does not answer waits alone.
    pub fn deliver(
        &mut self,
        receivers: &[Receiver],
        now: u64,
        mut send: impl FnMut(&Receiver, &Delivery) -> Option<u16>,
    ) {
        let mut silent = BTreeSet::new();
        for one in &mut self.deliveries {
            if one.state != State::Waiting || one.due > now || silent.contains(&one.receiver) {
                continue;
            }
            let Some(receiver) = receivers.iter().find(|r| r.name == one.receiver) else {
                one.state = State::Failed;
                continue;
            };
            one.code = send(receiver, one);
            one.attempts += 1;
            one.at = now;
            if one.code.is_some_and(|code| (200..300).contains(&code)) {
                one.state = State::Sent;
                self.last.insert(one.receiver.clone(), now);
                continue;
            }
            silent.insert(one.receiver.clone());
            match PAUSES.get(one.attempts as usize - 1) {
                Some(pause) => one.due = now + pause,
                None => one.state = State::Failed,
            }
        }
    }

    pub fn report(&self, receivers: &[Receiver], wrong: &[String], now: u64) -> String {
        let mut text = format!("at={now}\n");
        for one in receivers {
            let own = || self.deliveries.iter().filter(|d| d.receiver == one.name);
            let waiting = own().filter(|d| d.state == State::Waiting).count();
            let state = match own().rev().find(|d| d.attempts > 0) {
                None => "new",
                Some(last) if last.state == State::Sent => "good",
                Some(_) => "silent",
            };
            let last = self.last.get(&one.name).map_or("-".into(), u64::to_string);
            let signed = if one.key.is_some() {
                "signed"
            } else {
                "unsigned"
            };
            let kinds = if one.kinds.is_empty() {
                "-".into()
            } else {
                one.kinds.join(",")
            };
            text += &format!(
                "receiver {} {state} {waiting} {last} {signed} {kinds}\n",
                one.name
            );
        }
        for name in wrong {
            text += &format!("receiver {name} unusable 0 - - -\n");
        }
        for one in self.deliveries.iter().rev().take(MOST_TOLD) {
            let state = match one.state {
                State::Waiting => "waiting",
                State::Sent => "sent",
                State::Failed => "failed",
            };
            let code = one.code.map_or("-".into(), |code| code.to_string());
            let subject = sources::word(&one.subject);
            text += &format!(
                "sent {} {} {} {subject} {state} {} {} {code}\n",
                one.id, one.receiver, one.kind, one.attempts, one.at
            );
        }
        text
    }
}
