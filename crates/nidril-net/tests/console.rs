use nidril_net::{serve_console, Controller, Operator};
use nidril_pki::{agent_tls, controller_tls, Authority, Keys, Role, Validity};
use nidril_store::Store;
use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use time::OffsetDateTime;

static ID: AtomicU64 = AtomicU64::new(0);
const NAME: &str = "controller.internal";
const TOKEN: &str = "0123456789abcdef";

fn validity() -> Validity {
    Validity {
        from: OffsetDateTime::now_utc() - time::Duration::hours(1),
        lifetime: time::Duration::hours(2),
    }
}

/// A controller with one operator, and that operator's console.
fn console() -> SocketAddr {
    let dir = std::env::temp_dir().join(format!(
        "nidril-console-{}-{}",
        std::process::id(),
        ID.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&dir).unwrap();
    let authority = Authority::generate(validity()).unwrap();
    let identity = |name: &str, role| {
        let keys = Keys::generate().unwrap();
        let request = keys.signing_request().unwrap();
        let certificate = authority.issue(&request, name, role, validity()).unwrap();
        (keys, certificate)
    };
    let (keys, certificate) = identity(NAME, Role::Controller);
    let tls = controller_tls(authority.certificate(), certificate, &keys).unwrap();
    let controller = Arc::new(Controller::new(Store::open(&dir.join("state.db")).unwrap()));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (keys, certificate) = identity("ana", Role::Operator);
    let later = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3600;
    controller
        .add_operator(&certificate, "ana", later, None)
        .unwrap();
    thread::spawn(move || controller.serve(listener, Arc::new(tls), Duration::from_millis(200)));
    let tls = agent_tls(authority.certificate(), certificate, &keys).unwrap();
    let operator = Operator::new(address, NAME, tls).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let console = listener.local_addr().unwrap();
    let services = dir.join("services.json");
    fs::write(
        &services,
        r#"[{"name":"blog","url":"https://blog.example"}]"#,
    )
    .unwrap();
    thread::spawn(move || serve_console(listener, operator, TOKEN, services));
    console
}

fn send(address: SocketAddr, start: &str, headers: &str) -> String {
    let mut socket = TcpStream::connect(address).unwrap();
    let body = if start.starts_with("POST") { "{}" } else { "" };
    write!(
        socket,
        "{start} HTTP/1.1\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut reply = Vec::new();
    socket.read_to_end(&mut reply).unwrap();
    String::from_utf8_lossy(&reply).into_owned()
}

#[test]
fn the_pages_are_served_and_nothing_else_on_disk() {
    let address = console();
    let host = format!("Host: {address}\r\n");
    let page = send(address, "GET /", &host);
    assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
    assert!(page.contains("Content-Security-Policy"));
    for path in ["/../Cargo.toml", "/state.db", "/fonts/", "/web/app.mjs"] {
        let reply = send(address, &format!("GET {path}"), &host);
        assert!(reply.starts_with("HTTP/1.1 404"), "{path}");
    }
}

#[test]
fn a_call_needs_the_token_and_our_own_host_name() {
    let address = console();
    let host = format!("Host: {address}\r\n");
    let token = format!("X-Nidril-Token: {TOKEN}\r\n");

    let good = send(address, "POST /api/me", &format!("{host}{token}"));
    assert!(good.starts_with("HTTP/1.1 200 OK"), "{good}");
    assert!(good.contains(r#""principal":"ana""#));

    let links = send(address, "POST /api/services", &format!("{host}{token}"));
    assert!(links.contains("https://blog.example"), "{links}");
    let hidden = send(address, "POST /api/services", &host);
    assert!(hidden.starts_with("HTTP/1.1 401"), "{hidden}");

    let without = send(address, "POST /api/me", &host);
    assert!(without.starts_with("HTTP/1.1 401"), "{without}");
    let wrong = send(
        address,
        "POST /api/me",
        &format!("{host}X-Nidril-Token: guess\r\n"),
    );
    assert!(wrong.starts_with("HTTP/1.1 401"), "{wrong}");

    let rebound = format!("Host: attacker.example\r\n{token}");
    let reply = send(address, "POST /api/me", &rebound);
    assert!(reply.starts_with("HTTP/1.1 421"), "{reply}");
}
