use nidril_publish::ondemand::{is_domain, missing, Check, Domains, Settings, Standing};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn now() -> u64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    elapsed.as_secs()
}

/// An application that knows the names starting with `yes`, and fails for `odd`.
fn application() -> (std::net::SocketAddr, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let heard = asked.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let head = BufReader::new(&stream).lines().map(Result::unwrap);
            let head: Vec<String> = head.take_while(|line| !line.is_empty()).collect();
            let line = &head[0];
            let name = line.split("domain=").nth(1).unwrap();
            let name = name.split(' ').next().unwrap().to_string();
            let status = match &name[..3] {
                "yes" => "200 OK",
                "odd" => "500 Oops",
                _ => "404 Not Found",
            };
            heard.lock().unwrap().push(name);
            write!(stream, "HTTP/1.1 {status}\r\n\r\n").unwrap();
        }
    });
    (at, asked)
}

struct Lab {
    directory: PathBuf,
    asked: Arc<Mutex<Vec<String>>>,
    domains: Arc<Domains>,
}

impl Lab {
    fn new(name: &str, most: usize) -> Self {
        let directory =
            std::env::temp_dir().join(format!("nidril-ondemand-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(directory.join("served")).unwrap();
        let obtain = directory.join("obtain");
        let script = format!(
            "#!/bin/sh\necho \"$1\" >> {0}/orders\n[ \"$1\" != yes-not.example ] || exit 1\necho key > {0}/served/\"$1\".pem\n",
            directory.display()
        );
        fs::write(&obtain, script).unwrap();
        fs::set_permissions(&obtain, fs::Permissions::from_mode(0o755)).unwrap();
        let (at, asked) = application();
        let (domains, waiting) = Domains::new(Settings {
            listen: at,
            missing: directory.join("missing"),
            application: "shop".into(),
            check: Check {
                at,
                host: "shop.test".into(),
                path: "/known".into(),
            },
            served: directory.join("served"),
            status: directory.join("status"),
            most,
            obtain,
        })
        .unwrap();
        let domains = Arc::new(domains);
        let worker = domains.clone();
        thread::spawn(move || worker.work(&waiting));
        Self {
            directory,
            asked,
            domains,
        }
    }

    fn settled(&self, domain: &str) -> Standing {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            match self.domains.look(domain, now()) {
                Standing::Preparing if Instant::now() < end => {
                    thread::sleep(Duration::from_millis(20));
                }
                standing => return standing,
            }
        }
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.directory.join(name)).unwrap_or_default()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn only_a_domain_the_application_knows_reaches_the_authority() {
    let lab = Lab::new("known", 9);
    assert_eq!(lab.domains.look("yes.example", now()), Standing::Preparing);
    assert_eq!(lab.settled("yes.example"), Standing::Served);
    assert_eq!(lab.settled("no.example"), Standing::Refused);
    assert_eq!(lab.settled("odd.example"), Standing::Failed);
    assert_eq!(lab.settled("yes-not.example"), Standing::Failed);
    assert_eq!(lab.read("orders"), "yes.example\nyes-not.example\n");
    for _ in 0..5 {
        lab.domains.look("no.example", now());
    }
    let asked = lab.asked.lock().unwrap().clone();
    assert_eq!(asked.iter().filter(|name| *name == "no.example").count(), 1);
    let told = lab.read("status");
    for line in [
        "application=shop",
        "served=1",
        "domain yes.example served ",
        "domain no.example refused ",
    ] {
        assert!(told.contains(line), "{told}");
    }
}

#[test]
fn there_are_so_many_domains_and_one_no_longer_known_is_dropped() {
    let lab = Lab::new("most", 1);
    assert_eq!(lab.settled("yes.example"), Standing::Served);
    assert_eq!(lab.settled("yes2.example"), Standing::Failed);
    assert_eq!(lab.read("orders"), "yes.example\n");
    for name in ["no.example", "odd.example"] {
        fs::write(lab.directory.join(format!("served/{name}.pem")), "").unwrap();
    }
    lab.domains.review().unwrap();
    let kept = |name: &str| lab.directory.join(format!("served/{name}.pem")).exists();
    assert!(kept("yes.example") && kept("odd.example") && !kept("no.example"));
}

#[test]
fn what_is_not_a_domain_is_never_asked_about() {
    for good in ["a.example", "xn--caf-dma.example", "a-b.c.example"] {
        assert!(is_domain(good), "{good}");
    }
    let long = format!("{}.example", "a".repeat(64));
    for bad in [
        "",
        "example",
        "10.0.0.1",
        "A.example",
        "a..example",
        "-a.example",
        "a/b.example",
        "../x.example",
        "a.example.",
        "a.example:80",
        "a b.example",
        &long,
    ] {
        assert!(!is_domain(bad), "{bad}");
    }
    let served = Path::new("/srv/served");
    let said = |file: &str| {
        format!("<187>Jan  2 10:00:00 host nginx: 2027/01/02 [error] 7#7: *5 cannot load certificate \"{file}\": BIO_new_file() failed")
    };
    assert_eq!(
        missing(&said("/srv/served/a.example.pem"), served),
        Some("a.example")
    );
    for file in [
        "/srv/served/.pem",
        "/srv/served/../a.example.pem",
        "/etc/a.example.pem",
        "/srv/served/a.example.key",
    ] {
        assert_eq!(missing(&said(file), served), None, "{file}");
    }
}
