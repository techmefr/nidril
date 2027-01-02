//! The two addresses events are sent to. Publications run on their own thread.

use crate::{
    access::Access,
    digest,
    events::{pages_to_make, Event, Rejected},
    pipeline::Publisher,
    Outcome,
};
use std::{
    collections::BTreeSet,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::Arc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const TIMEOUT: Duration = Duration::from_secs(10);
/// How often previews nobody pushes to any more are looked for.
const EXPIRY: Duration = Duration::from_secs(60);
/// How often the console is answered.
const DESK: Duration = Duration::from_millis(300);
/// How often a rollout is looked at.
const LOOK: Duration = Duration::from_secs(5);
/// The address of the forge, already let through everywhere, with a secret.
const ASKED: &str = "/hooks/git?deploy=";
const MAX_HEAD: u64 = 8 * 1024;
/// The largest delivery GitHub makes.
const MAX_BODY: usize = 25 * 1024 * 1024;

#[derive(Default)]
struct Request {
    is_read: bool,
    path: String,
    signature: Option<String>,
    gitlab_token: Option<String>,
    authorization: Option<String>,
    preview: String,
    cookie: String,
    token: String,
    body: String,
}

fn read(stream: &TcpStream) -> io::Result<Request> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let mut reader = BufReader::new(stream.take(MAX_HEAD + MAX_BODY as u64));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let is_read = line.starts_with("GET ");
    let path = line
        .strip_prefix(if is_read { "GET " } else { "POST " })
        .and_then(|rest| rest.split(' ').next())
        .ok_or_else(bad)?
        .to_string();
    let (mut length, mut signature, mut authorization) = (0, None, None);
    let (mut bare, mut gitlab_token) = (None, None);
    let (mut preview, mut cookie, mut token) = Default::default();
    let mut head = 0;
    loop {
        line.clear();
        head += reader.read_line(&mut line)? as u64;
        if line == "\r\n" {
            break;
        }
        if head > MAX_HEAD || !line.ends_with('\n') {
            return Err(bad());
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim().to_string();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().map_err(|_| bad())?,
            "x-hub-signature-256" => signature = Some(value),
            "x-gitea-signature" | "x-forgejo-signature" => bare = Some(value),
            "x-gitlab-token" => gitlab_token = Some(value),
            "authorization" => authorization = Some(value),
            "x-nidril-preview" => preview = value,
            "x-nidril-cookie" => cookie = value,
            "x-nidril-token" => token = value,
            _ => {}
        }
    }
    if length > MAX_BODY {
        return Err(bad());
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(Request {
        is_read,
        path,
        signature: signature.or_else(|| bare.map(|hex| format!("sha256={hex}"))),
        gitlab_token,
        authorization,
        preview,
        cookie,
        token,
        body: String::from_utf8(body).map_err(|_| bad())?,
    })
}

/// Have pages made again. They are, one after the other, once this is answered.
fn refresh(publisher: &Publisher, request: &Request) -> (&'static str, String) {
    let authorization = request.authorization.as_deref();
    let paths = match pages_to_make(&publisher.secrets, authorization, &request.body) {
        Ok(paths) => paths,
        Err(Rejected::Forged) => return ("401 Unauthorized", String::new()),
        Err(Rejected::Ignored) => return ("400 Bad Request", "paths are expected".into()),
    };
    match publisher.ask_copies(&paths) {
        Ok(count) => ("202 Accepted", format!("asked {count}")),
        Err(e) => ("400 Bad Request", e.to_string()),
    }
}

/// A publication asked for by a secret address, in the log under its name only.
fn asked(publisher: &Publisher, token: &str) -> (&'static str, String) {
    let given = digest(token.as_bytes());
    let hooks = &publisher.config.hooks;
    // Compared as digests: the time taken says nothing of the secret.
    let Some((name, _)) = hooks.iter().find(|(_, known)| **known == given) else {
        return ("401 Unauthorized", String::new());
    };
    if publisher.config.manual {
        return ("204 No Content", String::new());
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let seed = format!("{name}-{}", now.unwrap_or_default().as_secs());
    match publisher.accept_by(&Event::Content(seed), &format!("hook:{name}")) {
        Ok((id, _)) => ("202 Accepted", format!("job {id}")),
        Err(e) => {
            eprintln!("event lost: {e}");
            ("500 Internal Server Error", String::new())
        }
    }
}

fn respond(publisher: &Publisher, request: &Request) -> (&'static str, String) {
    if request.path == "/hooks/pages" {
        return refresh(publisher, request);
    }
    if let Some((_, token)) = request
        .path
        .split_once(ASKED)
        .filter(|(before, _)| before.is_empty())
    {
        return asked(publisher, token);
    }
    let event = match request.path.as_str() {
        "/hooks/git" => match request.gitlab_token.as_deref() {
            Some(token) => {
                Event::gitlab(&publisher.config, &publisher.secrets, token, &request.body)
            }
            None => Event::git(
                &publisher.config,
                &publisher.secrets,
                request.signature.as_deref(),
                &request.body,
            ),
        },
        "/hooks/content" => Event::content(
            &publisher.secrets,
            request.authorization.as_deref(),
            &request.body,
        ),
        _ => return ("404 Not Found", String::new()),
    };
    // Authenticity is judged first: a forger learns nothing of the mode.
    let initiator = initiator(request);
    let event = event.and_then(|event| {
        if publisher.config.manual {
            Err(Rejected::Ignored)
        } else {
            Ok(event)
        }
    });
    match event.map(|event| publisher.accept_by(&event, &initiator)) {
        Ok(Ok((id, true))) => ("202 Accepted", format!("job {id}")),
        Ok(Ok((id, false))) => ("200 OK", format!("already job {id}")),
        Ok(Err(e)) => {
            eprintln!("event lost: {e}");
            ("500 Internal Server Error", String::new())
        }
        Err(Rejected::Ignored) => ("204 No Content", String::new()),
        Err(Rejected::Forged) => ("401 Unauthorized", String::new()),
    }
}

/// What nginx asks before it shows a preview to someone from outside.
fn gate(publisher: &Publisher, request: &Request) -> (&'static str, String) {
    let access = Access::new(&publisher.config);
    // nginx leaves what followed the address of the link.
    let path = request.path.split('?').next().unwrap_or_default();
    match path {
        "/access/check" if access.allows(&request.preview, &request.cookie, &request.token) => {
            ("204 No Content", String::new())
        }
        "/access/open" => match access.enter(&request.preview, &request.token) {
            Some(cookie) => (
                "303 See Other",
                format!("Location: /\r\nSet-Cookie: {cookie}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n"),
            ),
            None => ("403 Forbidden", String::new()),
        },
        _ => ("403 Forbidden", String::new()),
    }
}

/// Who the forge says pushed. Only read once the delivery proved authentic.
fn initiator(request: &Request) -> String {
    if request.path == "/hooks/content" {
        return "cms".into();
    }
    let body: serde_json::Value = serde_json::from_str(&request.body).unwrap_or_default();
    let who: String = body["sender"]["login"]
        .as_str()
        .or_else(|| body["user_username"].as_str())
        .unwrap_or("unknown")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
        .take(64)
        .collect();
    format!("git:{who}")
}

fn answer(publisher: &Publisher, mut stream: TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let request = read(&stream)?;
    let (status, headers, body) = if request.is_read {
        let (status, headers) = gate(publisher, &request);
        (status, headers, String::new())
    } else {
        let (status, body) = respond(publisher, &request);
        (status, String::new(), body)
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Settle what a crash left, then receive events and publish, until stopped.
pub fn serve(publisher: Arc<Publisher>, listener: TcpListener) -> Outcome<()> {
    let worker = publisher.clone();
    let mut looked = None;
    let mut moved = Instant::now();
    thread::spawn(move || loop {
        // Also settles a job a failed write left open.
        match worker.recover().and_then(|_| worker.run_next()) {
            Ok(Some(id)) => eprintln!("job {id} finished"),
            Ok(None) => {
                if looked.is_none_or(|at: Instant| at.elapsed() > EXPIRY) {
                    looked = Some(Instant::now());
                    if let Err(e) = worker.expire() {
                        eprintln!("old previews not looked for: {e}");
                    }
                }
                if moved.elapsed() > LOOK {
                    moved = Instant::now();
                    if let Err(e) = worker.settle().and_then(|()| worker.progress()) {
                        eprintln!("rollout not looked at: {e}");
                    }
                    if let Err(e) = worker.tidy_pages() {
                        eprintln!("old release not looked at: {e}");
                    }
                    if let Err(e) = worker.tidy_copies() {
                        eprintln!("copies of pages not looked at: {e}");
                    }
                }
                thread::sleep(Duration::from_secs(1));
            }
            Err(e) => {
                eprintln!("publication stopped: {e}");
                thread::sleep(Duration::from_secs(10));
            }
        }
    });
    if publisher.desk().is_some() {
        let desk = publisher.clone();
        // On its own: giving up does not wait for a build to end.
        thread::spawn(move || {
            let mut told: Option<Instant> = None;
            loop {
                if let Err(e) = desk.attend() {
                    eprintln!("request about the rollout lost: {e}");
                }
                if told.is_none_or(|at| at.elapsed() > LOOK) {
                    told = Some(Instant::now());
                    if let Err(e) = desk.tell() {
                        eprintln!("rollout not told: {e}");
                    }
                }
                thread::sleep(DESK);
            }
        });
    }
    if let Some(directory) = publisher.config.builds.clone() {
        let teller = publisher.clone();
        thread::spawn(move || {
            let mut told = BTreeSet::new();
            loop {
                if let Err(e) = teller.note_builds(&directory, &mut told) {
                    eprintln!("publications not listed: {e}");
                    thread::sleep(LOOK);
                }
                thread::sleep(Duration::from_secs(1));
            }
        });
    }
    if let Some(file) = publisher.config.statuses.clone() {
        let teller = publisher.clone();
        // On its own: a build under way is told too.
        thread::spawn(move || loop {
            if let Err(e) = teller.note_statuses(&file) {
                eprintln!("statuses not written: {e}");
                thread::sleep(LOOK);
            }
            thread::sleep(Duration::from_secs(1));
        });
    }
    if publisher.config.copies.is_some() {
        let copies = publisher.clone();
        // On its own: a slow page holds nothing else back.
        thread::spawn(move || loop {
            match copies.make_copy() {
                Ok(Some((_, Ok(())))) => {}
                Ok(Some((path, Err(e)))) => eprintln!("{path} not made again: {e}"),
                Ok(None) => thread::sleep(DESK),
                Err(e) => {
                    eprintln!("pages to make again not read: {e}");
                    thread::sleep(LOOK);
                }
            }
        });
    }
    for stream in listener.incoming() {
        let result = stream.and_then(|stream| answer(&publisher, stream));
        if let Err(e) = result {
            eprintln!("request lost: {e}");
            // A lasting fault must not spin.
            thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}
