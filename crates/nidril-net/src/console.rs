//! The web console on the operator's own machine. It serves the pages and
//! forwards API calls with the operator's certificate, so no key ever reaches
//! the browser. It answers on the loopback interface only, to the holder of the
//! token printed at start.

use crate::{wire, Operator};
use aws_lc_rs::digest::{digest, SHA256};
use std::{
    io::{self, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

const MAX_CONNECTIONS: usize = 32;
/// Browsers add cookies and client hints to what is sent to this address.
const MAX_REQUEST: usize = 32 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(10);

macro_rules! page {
    ($path:literal, $kind:expr) => {
        (
            concat!("/", $path),
            $kind,
            include_bytes!(concat!("../../../web/", $path)).as_slice(),
        )
    };
}

const SCRIPT: &str = "text/javascript; charset=utf-8";

/// Everything the browser may fetch; there is no path to any other file.
const PAGES: &[(&str, &str, &[u8])] = &[
    page!("index.html", "text/html; charset=utf-8"),
    page!("app.css", "text/css; charset=utf-8"),
    page!("screens.css", "text/css; charset=utf-8"),
    page!("app.mjs", SCRIPT),
    page!("facts.mjs", SCRIPT),
    page!("templates.mjs", SCRIPT),
    page!("screens.mjs", SCRIPT),
    page!("seal.mjs", SCRIPT),
    page!("lend.mjs", SCRIPT),
    page!("dotenv.mjs", SCRIPT),
    page!("wizard.mjs", SCRIPT),
    page!("api.mjs", SCRIPT),
    page!("demo.mjs", SCRIPT),
    page!("i18n.mjs", SCRIPT),
    page!("model.mjs", SCRIPT),
    page!("views.mjs", SCRIPT),
    page!("locales/pt.mjs", SCRIPT),
    page!("locales/es.mjs", SCRIPT),
    page!("locales/it.mjs", SCRIPT),
    page!("locales/de.mjs", SCRIPT),
    page!("locales/ar.mjs", SCRIPT),
    page!("locales/zh.mjs", SCRIPT),
    page!("locales/ko.mjs", SCRIPT),
    page!("locales/ja.mjs", SCRIPT),
    page!("palette.mjs", SCRIPT),
    page!("flags/fr.svg", "image/svg+xml"),
    page!("flags/en.svg", "image/svg+xml"),
    page!("flags/pt.svg", "image/svg+xml"),
    page!("flags/es.svg", "image/svg+xml"),
    page!("flags/it.svg", "image/svg+xml"),
    page!("flags/de.svg", "image/svg+xml"),
    page!("flags/ar.svg", "image/svg+xml"),
    page!("flags/zh.svg", "image/svg+xml"),
    page!("flags/ko.svg", "image/svg+xml"),
    page!("flags/ja.svg", "image/svg+xml"),
    page!("sample.json", "application/json"),
    page!("logo.png", "image/png"),
    page!("favicon.svg", "image/svg+xml"),
    page!("fonts/asap.woff", "font/woff"),
    page!("fonts/asap-condensed-bold.woff", "font/woff"),
    page!("fonts/inconsolata.woff", "font/woff"),
    page!("fonts/space-grotesk-bold.woff", "font/woff"),
    page!("fonts/inter.woff", "font/woff"),
    page!("fonts/inter-bold.woff", "font/woff"),
    page!("fonts/manrope-bold.woff", "font/woff"),
    page!("fonts/dm-sans.woff", "font/woff"),
    page!("fonts/dm-sans-bold.woff", "font/woff"),
    page!("fonts/plex.woff", "font/woff"),
    page!("fonts/plex-bold.woff", "font/woff"),
    page!("icons/home.svg", "image/svg+xml"),
    page!("icons/server.svg", "image/svg+xml"),
    page!("icons/task.svg", "image/svg+xml"),
    page!("icons/shield.svg", "image/svg+xml"),
    page!("icons/activity.svg", "image/svg+xml"),
    page!("icons/upload.svg", "image/svg+xml"),
    page!("icons/folder.svg", "image/svg+xml"),
    page!("icons/cube.svg", "image/svg+xml"),
    page!("icons/store.svg", "image/svg+xml"),
    page!("icons/data.svg", "image/svg+xml"),
    page!("icons/chart.svg", "image/svg+xml"),
    page!("icons/settings.svg", "image/svg+xml"),
    page!("icons/bell.svg", "image/svg+xml"),
    page!("icons/sun.svg", "image/svg+xml"),
    page!("icons/plus.svg", "image/svg+xml"),
    page!("icons/search.svg", "image/svg+xml"),
    page!("icons/user.svg", "image/svg+xml"),
    page!("icons/check.svg", "image/svg+xml"),
    page!("icons/clock.svg", "image/svg+xml"),
    page!("icons/globe.svg", "image/svg+xml"),
    page!("icons/key.svg", "image/svg+xml"),
    page!("icons/download.svg", "image/svg+xml"),
    page!("icons/package.svg", "image/svg+xml"),
    page!("icons/terminal.svg", "image/svg+xml"),
    page!("icons/group.svg", "image/svg+xml"),
    page!("icons/network.svg", "image/svg+xml"),
    page!("icons/plug.svg", "image/svg+xml"),
    page!("icons/refresh.svg", "image/svg+xml"),
    page!("icons/arrow.svg", "image/svg+xml"),
    page!("icons/warning.svg", "image/svg+xml"),
];

struct Console {
    operator: Operator,
    token: Vec<u8>,
    hosts: [String; 2],
    services: PathBuf,
    open: AtomicUsize,
}

struct Reply {
    status: &'static str,
    kind: &'static str,
    body: Vec<u8>,
}

fn plain(status: &'static str) -> Reply {
    Reply {
        status,
        kind: "text/plain; charset=utf-8",
        body: status.as_bytes().to_vec(),
    }
}

/// Serve until the process is stopped. `services` is the operator's own list of
/// links for the home page; it may not exist.
pub fn serve_console(
    listener: TcpListener,
    operator: Operator,
    token: &str,
    services: PathBuf,
) -> io::Result<()> {
    let address = listener.local_addr()?;
    if !address.ip().is_loopback() {
        return Err(io::Error::other("the console listens on loopback only"));
    }
    let console = Arc::new(Console {
        operator,
        token: digest(&SHA256, token.as_bytes()).as_ref().to_vec(),
        hosts: [address.to_string(), format!("localhost:{}", address.port())],
        services,
        open: AtomicUsize::new(0),
    });
    for socket in listener.incoming() {
        let Ok(socket) = socket else {
            thread::sleep(Duration::from_millis(50));
            continue;
        };
        if console.open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            console.open.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let console = console.clone();
        thread::spawn(move || {
            // A browser opens spare connections: a quiet one is not an error.
            let _ = console.answer(socket);
            console.open.fetch_sub(1, Ordering::SeqCst);
        });
    }
    Ok(())
}

impl Console {
    fn answer(&self, mut socket: TcpStream) -> io::Result<()> {
        socket.set_read_timeout(Some(IO_TIMEOUT))?;
        socket.set_write_timeout(Some(IO_TIMEOUT))?;
        let request = wire::read_at_most(&mut socket, MAX_REQUEST)?;
        let reply = self.route(&request);
        write!(
            socket,
            "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
             Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\
             Referrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
             Content-Security-Policy: default-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\
             Connection: close\r\n\r\n",
            reply.status,
            reply.kind,
            reply.body.len()
        )?;
        socket.write_all(&reply.body)?;
        socket.flush()
    }

    fn route(&self, request: &wire::Message) -> Reply {
        // A page elsewhere reaching this port by a name of its own is refused.
        if !request
            .header("host")
            .is_some_and(|host| self.hosts.iter().any(|ours| ours == host))
        {
            return plain("421 Misdirected Request");
        }
        let mut words = request.start.split(' ');
        let (method, path) = (words.next(), words.next().unwrap_or(""));
        let path = path.split('?').next().unwrap_or("");
        match (method, path.strip_prefix("/api/")) {
            (Some("POST"), Some(call)) => self.forward(request, call),
            (Some("GET"), None) => {
                let path = if path == "/" { "/index.html" } else { path };
                PAGES.iter().find(|(name, ..)| *name == path).map_or_else(
                    || plain("404 Not Found"),
                    |(_, kind, body)| Reply {
                        status: "200 OK",
                        kind,
                        body: body.to_vec(),
                    },
                )
            }
            _ => plain("405 Method Not Allowed"),
        }
    }

    fn forward(&self, request: &wire::Message, call: &str) -> Reply {
        let token = request.header("x-nidril-token").unwrap_or("");
        if digest(&SHA256, token.as_bytes()).as_ref() != self.token {
            return plain("401 Unauthorized");
        }
        // Read at each call, so that editing the file is enough.
        if call == "services" {
            let body = std::fs::read(&self.services).unwrap_or_else(|_| b"[]".to_vec());
            return Reply {
                status: "200 OK",
                kind: "application/json",
                body,
            };
        }
        match self.operator.call(call, &request.body) {
            Ok((status, body)) => Reply {
                status: match status {
                    200 => "200 OK",
                    400 => "400 Bad Request",
                    403 => "403 Forbidden",
                    404 => "404 Not Found",
                    409 => "409 Conflict",
                    _ => "500 Internal Server Error",
                },
                kind: "application/json",
                body: body.into_bytes(),
            },
            Err(e) => {
                eprintln!("controller: {e}");
                plain("502 Bad Gateway")
            }
        }
    }
}
