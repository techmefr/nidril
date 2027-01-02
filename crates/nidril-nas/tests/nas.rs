//! Two NAS that are not there: what they are asked is written down, so that a
//! question that changes something would be seen.

use nidril_nas::{Nas, Product};
use rustls::{
    crypto::aws_lc_rs,
    pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer},
    ServerConfig, ServerConnection, StreamOwned,
};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
};

const KEY: &str = "1-mock-key-of-a-reader";
const TEXT: u8 = 0x81;

type Line = StreamOwned<ServerConnection, TcpStream>;
type Asked = Arc<Mutex<Vec<String>>>;

struct Mock {
    port: u16,
    certificate: PathBuf,
    asked: Asked,
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("nidril-nas-{}-{name}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn serve(name: &str, answer: fn(&mut Line, &Asked)) -> Mock {
    let key = rcgen::KeyPair::generate().unwrap();
    // No name of the host in it: that is how they come out of the box.
    let own = rcgen::CertificateParams::new(vec!["nas.invalid".into()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    let certificate = folder(name).join("nas.pem");
    fs::write(&certificate, own.pem()).unwrap();
    let secret = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der()));
    let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![own.der().clone()], secret)
        .unwrap();
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Asked::default();
    let seen = asked.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let connection = ServerConnection::new(config.clone()).unwrap();
            answer(&mut StreamOwned::new(connection, stream), &seen);
        }
    });
    Mock {
        port,
        certificate,
        asked,
    }
}

fn head(line: &mut Line) -> Option<String> {
    let mut read = Vec::new();
    let mut byte = [0];
    while !read.ends_with(b"\r\n\r\n") {
        line.read_exact(&mut byte).ok()?;
        read.push(byte[0]);
    }
    Some(String::from_utf8(read).unwrap())
}

fn hear(line: &mut Line) -> Option<Value> {
    let mut start = [0; 2];
    line.read_exact(&mut start).ok()?;
    assert_ne!(start[1] & 0x80, 0, "what is asked has to be masked");
    let length = match start[1] & 0x7f {
        126 => {
            let mut long = [0; 2];
            line.read_exact(&mut long).unwrap();
            usize::from(u16::from_be_bytes(long))
        }
        short => usize::from(short),
    };
    let mut mask = [0; 4];
    line.read_exact(&mut mask).unwrap();
    let mut text = vec![0; length];
    line.read_exact(&mut text).unwrap();
    for (at, byte) in text.iter_mut().enumerate() {
        *byte ^= mask[at % 4];
    }
    Some(serde_json::from_slice(&text).unwrap())
}

fn frame(line: &mut Line, kind: u8, text: &[u8]) {
    let mut frame = vec![kind];
    if text.len() < 126 {
        frame.push(u8::try_from(text.len()).unwrap());
    } else {
        frame.push(126);
        frame.extend(u16::try_from(text.len()).unwrap().to_be_bytes());
    }
    frame.extend(text);
    line.write_all(&frame).unwrap();
    line.flush().unwrap();
}

fn truenas(line: &mut Line, asked: &Asked) {
    if head(line).is_none() {
        return;
    }
    line.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n")
        .unwrap();
    line.flush().unwrap();
    while let Some(question) = hear(line) {
        let method = question["method"].as_str().unwrap().to_string();
        asked.lock().unwrap().push(method.clone());
        let disk = |name: &str, status: &str, errors: u64| json!({ "type": "DISK", "disk": name, "status": status, "children": [], "stats": { "read_errors": errors, "write_errors": 0, "checksum_errors": 0 } });
        let result = match method.as_str() {
            "auth.login_ex" if question["params"][0]["api_key"] == KEY => {
                json!({ "response_type": "SUCCESS", "user_info": { "privilege": { "roles": ["READONLY_ADMIN", "POOL_READ"] } } })
            }
            "auth.login_ex" => json!({ "response_type": "AUTH_ERR" }),
            "pool.query" => json!([
                { "name": "tank", "status": "DEGRADED", "healthy": false, "warning": false, "size": 1000, "allocated": 420,
                  "topology": { "data": [{ "type": "MIRROR", "name": "mirror-0", "status": "DEGRADED", "children": [disk("sda", "ONLINE", 0), disk("sdb", "FAULTED", 3)] }], "cache": [disk("sdc", "ONLINE", 7)] } },
                { "name": "boot", "status": "ONLINE", "healthy": true, "warning": false, "size": null, "allocated": null, "topology": null },
            ]),
            "disk.query" => json!([{}, {}, {}, {}]),
            "alert.list" => json!([
                { "level": "CRITICAL", "dismissed": false, "formatted": "Pool tank is <b>DEGRADED</b>:\nreplace a disk" },
                { "level": "WARNING", "dismissed": true, "formatted": "Already seen" },
                { "level": "INFO", "dismissed": false, "formatted": "An update is there" },
            ]),
            _ => {
                let refused =
                    json!({ "jsonrpc": "2.0", "id": question["id"], "error": { "code": -32001 } });
                frame(line, TEXT, refused.to_string().as_bytes());
                continue;
            }
        };
        // Another message first, then the answer in two pieces with a call between.
        frame(
            line,
            TEXT,
            br#"{"jsonrpc":"2.0","method":"collection_update"}"#,
        );
        let text = json!({ "jsonrpc": "2.0", "id": question["id"], "result": result }).to_string();
        let (start, end) = text.as_bytes().split_at(10);
        frame(line, 0x01, start);
        frame(line, 0x89, b"");
        frame(line, 0x80, end);
        let mut pong = [0; 6];
        line.read_exact(&mut pong).unwrap();
        assert_eq!(pong[0], 0x8a);
    }
}

fn unraid(line: &mut Line, asked: &Asked) {
    let Some(head) = head(line) else { return };
    let length = head
        .lines()
        .find_map(|one| one.strip_prefix("Content-Length: "))
        .unwrap();
    let mut body = vec![0; length.parse().unwrap()];
    line.read_exact(&mut body).unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    let query = body["query"].as_str().unwrap().to_string();
    asked.lock().unwrap().push(query.clone());
    let answer = if !head.contains(&format!("x-api-key: {KEY}\r\n")) {
        json!({ "data": null, "errors": [{ "message": "Forbidden" }] })
    } else if query.contains("array") {
        json!({ "data": { "array": { "state": "STARTED",
            "parities": [{ "name": "parity", "status": "DISK_OK", "numErrors": "0" }, { "name": "parity2", "status": "DISK_NP", "numErrors": null }],
            "disks": [{ "name": "disk1", "status": "DISK_DSBL", "numErrors": "12" }, { "name": "disk2", "status": "DISK_OK", "numErrors": "4" }],
            "caches": [] } } })
    } else if query.contains("notifications") {
        json!({ "data": { "notifications": { "warningsAndAlerts": [{ "title": "Array", "subject": "disk1 is disabled", "importance": "ALERT" }] } } })
    } else if query.contains("docker") {
        json!({ "data": { "docker": { "containers": [
            { "names": ["/photos"], "state": "EXITED", "autoStart": true },
            { "names": ["/once"], "state": "EXITED", "autoStart": false },
            { "names": ["/web"], "state": "RUNNING", "autoStart": true },
        ] } } })
    } else {
        json!({ "data": { "me": { "roles": ["ADMIN"] } } })
    };
    let text = answer.to_string();
    write!(
        line,
        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{text}",
        text.len()
    )
    .unwrap();
    line.conn.send_close_notify();
    let _ = line.flush();
}

fn nas(name: &str, product: Product, mock: &Mock, key: &str) -> Nas {
    let file = folder(name).join("key");
    fs::write(&file, format!("{key}\n")).unwrap();
    Nas {
        name: "attic".into(),
        product,
        host: "127.0.0.1".into(),
        port: mock.port,
        user: "nidril".into(),
        key: file,
        certificate: Some(mock.certificate.clone()),
        authorities: Path::new("/none").into(),
    }
}

#[test]
fn a_truenas_with_a_lost_disk_says_so_and_is_only_read() {
    let mock = serve("truenas", truenas);
    let report = nas("truenas", Product::TrueNas, &mock, KEY).report(1000);
    let expected = "nas truenas here 1000
unread apps
key reads
pools 2
pool tank bad degraded:42%
pool boot good online
disks 4
disk sdb bad faulted
disk sdc worn errors:7
alerts 1
alert bad Pool tank is DEGRADED: replace a disk
";
    assert_eq!(report, expected);
    let asked = mock.asked.lock().unwrap();
    let known = [
        "auth.login_ex",
        "pool.query",
        "disk.query",
        "alert.list",
        "app.query",
    ];
    assert_eq!(*asked, known);
}

#[test]
fn an_unraid_with_a_disabled_disk_says_so_and_is_only_read() {
    let mock = serve("unraid", unraid);
    let report = nas("unraid", Product::Unraid, &mock, KEY).report(1000);
    let expected = "nas unraid here 1000
pools 1
pool array bad started
disks 3
disk disk1 bad dsbl
disk disk2 worn errors:4
alerts 1
alert bad Array disk1 is disabled
apps 3
app photos worn exited
key writes
";
    assert_eq!(report, expected);
    let asked = mock.asked.lock().unwrap();
    assert!(asked.iter().all(|one| one.starts_with("query {")));
}

#[test]
fn a_wrong_key_another_certificate_or_nobody_is_told_apart() {
    for (name, product, answer) in [
        (
            "refused-t",
            Product::TrueNas,
            truenas as fn(&mut Line, &Asked),
        ),
        ("refused-u", Product::Unraid, unraid),
    ] {
        let mock = serve(name, answer);
        let report = nas(name, product, &mock, "another-key").report(7);
        assert!(report.ends_with(" refused 7\n"), "{report}");
        assert!(mock.asked.lock().unwrap().len() <= 4);
    }
    let mock = serve("changed", |_, asked| {
        asked.lock().unwrap().push("heard".into())
    });
    let other = serve("other", truenas);
    let mut changed = nas("changed", Product::TrueNas, &mock, KEY);
    changed.certificate = Some(other.certificate);
    changed.port = other.port;
    fs::write(
        changed.certificate.as_ref().unwrap(),
        fs::read(&mock.certificate).unwrap(),
    )
    .unwrap();
    assert_eq!(changed.report(7), "nas truenas silent 7\n");
    assert!(other.asked.lock().unwrap().is_empty());
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    changed.port = closed.local_addr().unwrap().port();
    drop(closed);
    assert_eq!(changed.report(7), "nas truenas silent 7\n");
}
