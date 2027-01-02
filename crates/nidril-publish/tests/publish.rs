use aws_lc_rs::hmac;
use nidril_core::job::JobState;
use nidril_publish::{
    serve, Access, After, Before, Config, Copies, Event, Previews, Probe, Publisher, Rejected,
    Secrets, RELEASE_FILE,
};
use std::os::unix::fs::PermissionsExt;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

static ID: AtomicU64 = AtomicU64::new(0);
const SECRET: &str = "webhook-canary-7d1f4b9a2c";
const TOKEN: &str = "cms-canary-52e8a0c1d9f3";
const REFRESH: &str = "refresh-canary-9c3a7e10b64f";
const READ: &str = "read-canary-0b7e3f5a81c2";

/// What the stand-in web server does with `current/`.
#[derive(Clone, Copy, PartialEq)]
enum Web {
    Follows,
    /// Keeps answering 200 with whatever it served first.
    Stale,
    /// Answers 200 with something else entirely.
    Wrong,
}

struct Lab {
    dir: PathBuf,
    web: SocketAddr,
    mode: Arc<Mutex<Web>>,
}

impl Lab {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "nidril-publish-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(dir.join("repo")).unwrap();
        fs::create_dir(dir.join("root")).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let web = listener.local_addr().unwrap();
        let mode = Arc::new(Mutex::new(Web::Follows));
        let lab = Self { dir, web, mode };
        lab.web_server(listener);
        lab.git(&["init", "--quiet", "--initial-branch=main"]);
        lab.commit(
            "mkdir -p dist/preview && cp page dist/index.html && echo draft > dist/preview/index.html",
            "one",
        );
        lab
    }

    fn web_server(&self, listener: TcpListener) {
        let current = self.dir.join("root/current");
        let previews = self.dir.join("previews");
        let mode = self.mode.clone();
        thread::spawn(move || {
            let mut first: Option<PathBuf> = None;
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                // A preview is asked for by its own host name.
                let mut served = current.clone();
                let mut header = String::new();
                while reader.read_line(&mut header).unwrap() > 2 {
                    let host = header.trim().strip_prefix("Host: ");
                    if let Some(name) = host.and_then(|h| h.strip_suffix(".preview.test")) {
                        served = previews.join(name).join("current");
                    }
                    header.clear();
                }
                let path = line
                    .split(' ')
                    .nth(1)
                    .unwrap_or("/")
                    .trim_start_matches('/');
                let file = if path.is_empty() { "index.html" } else { path };
                let release = match *mode.lock().unwrap() {
                    Web::Follows => fs::canonicalize(&served).ok(),
                    Web::Stale => first.clone(),
                    Web::Wrong => {
                        let _ = stream.write_all(b"HTTP/1.0 200 OK\r\n\r\nsomething else");
                        continue;
                    }
                };
                if first.is_none() {
                    first = release.clone();
                }
                let body = release.and_then(|r| fs::read_to_string(r.join(file)).ok());
                let reply = match body {
                    Some(body) => format!("HTTP/1.0 200 OK\r\n\r\n{body}"),
                    None => "HTTP/1.0 404 Not Found\r\n\r\n".into(),
                };
                let _ = stream.write_all(reply.as_bytes());
            }
        });
    }

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(self.dir.join("repo"))
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}");
        String::from_utf8(output.stdout).unwrap().trim().into()
    }

    /// Commit a site and its build script; return the commit.
    fn commit(&self, script: &str, page: &str) -> String {
        fs::write(self.dir.join("repo/build.sh"), script).unwrap();
        fs::write(self.dir.join("repo/page"), page).unwrap();
        self.git(&["add", "-A"]);
        self.git(&["commit", "--quiet", "--allow-empty", "-m", page]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn config(&self) -> Config {
        let json = serde_json::json!({
            "listen": "127.0.0.1:0",
            "repository": "me/site",
            "branch": "main",
            "source": self.dir.join("repo"),
            "build": ["sh", "build.sh"],
            "output": "dist",
            "timeout_seconds": 5,
            "root": self.dir.join("root"),
            "state": self.dir.join("state"),
            "check": self.web,
            "check_host": "site.test",
            "exclude": ["preview"],
            "environment": { "CMS_REQUIRED": "true" },
        });
        let path = self.dir.join("config.json");
        fs::write(&path, json.to_string()).unwrap();
        Config::load(&path).unwrap()
    }

    fn secrets(&self) -> Secrets {
        Secrets {
            webhook: SECRET.into(),
            cms: Some(TOKEN.into()),
            refresh: Some(REFRESH.into()),
            build: [("CMS_TOKEN".to_string(), READ.to_string())].into(),
            public: Default::default(),
        }
    }

    fn publisher(&self) -> Publisher {
        Publisher::new(self.config(), self.secrets()).unwrap()
    }

    fn publish(&self, commit: &str) -> (JobState, String) {
        let publisher = self.publisher();
        let (id, _) = publisher
            .accept(&Event::Git(commit.parse().unwrap()))
            .unwrap();
        assert_eq!(publisher.run_next().unwrap(), Some(id));
        publisher.job(id).unwrap()
    }

    fn live(&self) -> String {
        fs::read_to_string(self.dir.join("root/current/index.html")).unwrap_or_default()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn push(repository: &str, branch: &str, after: &str) -> String {
    serde_json::json!({
        "ref": format!("refs/heads/{branch}"),
        "after": after,
        "repository": { "full_name": repository },
    })
    .to_string()
}

fn sign(secret: &str, body: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let tag = hmac::sign(&key, body.as_bytes());
    let hex: String = tag.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256={hex}")
}

#[test]
fn only_an_authentic_event_of_the_approved_branch_is_accepted() {
    let lab = Lab::new();
    let (config, secrets) = (lab.config(), lab.secrets());
    let commit = "a".repeat(40);
    let body = push("me/site", "main", &commit);
    let git = |signature: Option<&str>, body: &str| Event::git(&config, &secrets, signature, body);

    let signed = sign(SECRET, &body);
    assert_eq!(
        git(Some(&signed), &body),
        Ok(Event::Git(commit.parse().unwrap()))
    );
    let forged = sign("another-secret-entirely", &body);
    for signature in [None, Some(forged.as_str()), Some("sha256=zz")] {
        assert_eq!(git(signature, &body), Err(Rejected::Forged));
    }
    assert_eq!(
        git(Some(&signed), &(body.clone() + " ")),
        Err(Rejected::Forged)
    );
    for body in [
        push("me/site", "draft", &commit),
        push("someone/else", "main", &commit),
        push("me/site", "main", &"0".repeat(40)),
        push("me/site", "main", "main"),
    ] {
        assert_eq!(
            git(Some(&sign(SECRET, &body)), &body),
            Err(Rejected::Ignored)
        );
    }

    let content = |token: Option<&str>| Event::content(&secrets, token, "{}");
    assert!(content(Some(&format!("Bearer {TOKEN}"))).is_ok());
    for token in [None, Some("Bearer wrong"), Some(TOKEN)] {
        assert_eq!(content(token), Err(Rejected::Forged));
    }
}

#[test]
fn a_replayed_delivery_over_the_network_makes_no_second_job() {
    let lab = Lab::new();
    let commit = lab.git(&["rev-parse", "HEAD"]);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let publisher = Arc::new(lab.publisher());
    let served = publisher.clone();
    thread::spawn(move || serve(served, listener).unwrap());
    let send = |path: &str, header: &str, body: &str| {
        let mut stream = TcpStream::connect(address).unwrap();
        write!(
            stream,
            "POST {path} HTTP/1.1\r\n{header}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    };
    let body = push("me/site", "main", &commit);
    let header = format!("X-Hub-Signature-256: {}", sign(SECRET, &body));
    assert!(send("/hooks/git", "X-Nothing: 1", &body).starts_with("HTTP/1.1 401"));
    assert!(send("/hooks/git", &header, &body).starts_with("HTTP/1.1 202"));
    assert!(send("/hooks/git", &header, &body).starts_with("HTTP/1.1 200"));
    for _ in 0..200 {
        if publisher.job(1).unwrap().0 == JobState::Succeeded {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(publisher.job(1).unwrap().0, JobState::Succeeded);
    assert!(publisher.job(2).is_err());
    assert_eq!(lab.live(), "one");
}

#[test]
fn a_release_is_built_sealed_and_checked_without_the_preview() {
    let lab = Lab::new();
    let commit = lab.git(&["rev-parse", "HEAD"]);
    let (state, report) = lab.publish(&commit);
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert!(report.contains(&format!("commit={commit}")) && report.contains("sha256="));
    assert_eq!(lab.live(), "one");
    let current = lab.dir.join("root/current");
    assert!(!current.join("preview").exists());
    assert_eq!(
        fs::read_to_string(current.join(RELEASE_FILE))
            .unwrap()
            .trim(),
        commit
    );
}

#[test]
fn a_new_content_event_republishes_the_branch_as_another_release() {
    let lab = Lab::new();
    let commit = lab.git(&["rev-parse", "HEAD"]);
    assert_eq!(lab.publish(&commit).0, JobState::Succeeded);
    let publisher = lab.publisher();
    let event = Event::content(
        &lab.secrets(),
        Some(&format!("Bearer {TOKEN}")),
        "{\"n\":1}",
    );
    let (id, created) = publisher.accept(&event.unwrap()).unwrap();
    assert!(created);
    publisher.run_next().unwrap();
    let (state, report) = publisher.job(id).unwrap();
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert!(!report.contains(&format!("release={commit}")));
}

#[test]
fn a_build_that_fails_hangs_or_leaks_a_secret_publishes_nothing() {
    let lab = Lab::new();
    assert_eq!(
        lab.publish(&lab.git(&["rev-parse", "HEAD"])).0,
        JobState::Succeeded
    );
    let cases = [
        // The content system is unreachable, and the site requires it.
        (
            "test \"$CMS_REQUIRED\" = true || exit 0; test -f content-from-cms",
            "the build failed",
        ),
        (
            &*format!("mkdir dist && echo {SECRET} > dist/index.html"),
            "a secret is in the artifact",
        ),
        (
            "mkdir dist && echo \"$CMS_TOKEN\" > dist/index.html",
            "a secret is in the artifact",
        ),
        ("sleep 60", "out of time"),
        (
            &*format!("mkdir dist && echo {TOKEN} > dist/index.html"),
            "a secret is in the artifact",
        ),
        (
            "mkdir dist && ln -s /etc/hostname dist/index.html",
            "only files",
        ),
    ];
    for (script, reason) in cases {
        let commit = lab.commit(script, reason);
        let (state, report) = lab.publish(&commit);
        assert_eq!(state, JobState::Failed, "{reason}");
        assert!(report.contains(reason), "{reason}: {report}");
        for secret in [SECRET, TOKEN, READ] {
            assert!(!report.contains(secret));
        }
        assert_eq!(lab.live(), "one", "{reason}");
    }
}

#[test]
fn a_commit_outside_the_approved_branch_is_not_built() {
    let lab = Lab::new();
    lab.git(&["checkout", "--quiet", "-b", "draft"]);
    let aside = lab.commit("mkdir dist && cp page dist/index.html", "draft");
    lab.git(&["checkout", "--quiet", "main"]);
    let (state, report) = lab.publish(&aside);
    assert_eq!(state, JobState::Failed, "{report}");
    assert_eq!(lab.live(), "");
}

#[test]
fn an_old_release_still_answering_is_not_a_success() {
    let lab = Lab::new();
    let first = lab.git(&["rev-parse", "HEAD"]);
    assert_eq!(lab.publish(&first).0, JobState::Succeeded);
    *lab.mode.lock().unwrap() = Web::Stale;
    let second = lab.commit("mkdir dist && cp page dist/index.html", "two");
    let (state, report) = lab.publish(&second);
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("is back and verified"), "{report}");
    assert_eq!(lab.live(), "one");
}

#[test]
fn a_publication_cut_by_a_crash_is_settled_by_looking_not_by_running_again() {
    let lab = Lab::new();
    let commit = lab.git(&["rev-parse", "HEAD"]);
    let publisher = lab.publisher();
    let (id, _) = publisher
        .accept(&Event::Git(commit.parse().unwrap()))
        .unwrap();
    {
        // As left by a process that died after deciding and before doing.
        let mut store = nidril_store::Store::open(&lab.dir.join("state/publish.db")).unwrap();
        store.advance(id, JobState::Running).unwrap();
    }
    assert_eq!(lab.publisher().recover().unwrap(), 1);
    assert_eq!(publisher.job(id).unwrap().0, JobState::Failed);
    assert_eq!(publisher.run_next().unwrap(), None);
    assert_eq!(lab.live(), "");
    assert!(!Path::new(&lab.dir.join("root/current")).exists());
}

#[test]
fn a_first_release_that_is_not_served_is_withdrawn() {
    let lab = Lab::new();
    *lab.mode.lock().unwrap() = Web::Wrong;
    let (state, report) = lab.publish(&lab.git(&["rev-parse", "HEAD"]));
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("withdrawn"), "{report}");
    assert!(!lab.dir.join("root/current").exists());
}

#[test]
fn an_older_commit_delivered_late_does_not_replace_a_newer_one() {
    let lab = Lab::new();
    let old = lab.git(&["rev-parse", "HEAD"]);
    let new = lab.commit("mkdir dist && cp page dist/index.html", "two");
    assert_eq!(lab.publish(&new).0, JobState::Succeeded);
    let (state, report) = lab.publish(&old);
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("older than what is live"), "{report}");
    assert_eq!(lab.live(), "two");
}

#[test]
fn a_failed_publication_can_be_asked_again_and_a_successful_one_cannot() {
    let lab = Lab::new();
    let commit = lab.commit(
        "test -f ../ready && mkdir dist && cp page dist/index.html",
        "r",
    );
    assert_eq!(lab.publish(&commit).0, JobState::Failed);
    fs::write(lab.dir.join("state/ready"), "").unwrap();
    let publisher = lab.publisher();
    let again = publisher.retry(1).unwrap();
    publisher.run_next().unwrap();
    assert_eq!(publisher.job(again).unwrap().0, JobState::Succeeded);
    assert!(publisher.retry(again).is_err());
}

#[test]
fn a_crash_after_activation_is_settled_once_the_server_answers() {
    let lab = Lab::new();
    let commit = lab.git(&["rev-parse", "HEAD"]);
    assert_eq!(lab.publish(&commit).0, JobState::Succeeded);
    let second = lab.commit("mkdir dist && cp page dist/index.html", "two");
    let publisher = lab.publisher();
    let (id, _) = publisher
        .accept(&Event::Git(second.parse().unwrap()))
        .unwrap();
    // Activated by hand, as by a process that died before checking.
    let built = lab.dir.join("built");
    fs::create_dir(&built).unwrap();
    fs::write(built.join("index.html"), "two").unwrap();
    fs::write(built.join(RELEASE_FILE), &second).unwrap();
    nidril_static::deploy(
        &lab.dir.join("root"),
        &built,
        &second.parse().unwrap(),
        &nidril_static::Policy::default(),
    )
    .unwrap();
    {
        let mut store = nidril_store::Store::open(&lab.dir.join("state/publish.db")).unwrap();
        store.advance(id, JobState::Running).unwrap();
        store
            .set_output(id, &format!("release={second}\ncommit={second}"))
            .unwrap();
    }

    // The web server is not up yet: nothing is rolled back, nothing is decided.
    let mut silent = lab.config();
    silent.check = "127.0.0.1:1".parse().unwrap();
    let early = Publisher::new(silent, lab.secrets()).unwrap();
    assert_eq!(early.recover().unwrap(), 0);
    assert_eq!(early.run_next().unwrap(), None);
    assert_eq!(publisher.job(id).unwrap().0, JobState::Unknown);
    assert_eq!(lab.live(), "two");

    assert_eq!(publisher.recover().unwrap(), 1);
    assert_eq!(publisher.job(id).unwrap().0, JobState::Succeeded);
}

#[test]
fn a_content_call_replayed_over_the_network_makes_no_second_job() {
    let lab = Lab::new();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let publisher = Arc::new(lab.publisher());
    thread::spawn(move || serve(publisher, listener).unwrap());
    let send = |token: &str| {
        let mut stream = TcpStream::connect(address).unwrap();
        write!(
            stream,
            "POST /hooks/content HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 2\r\n\r\n{{}}"
        )
        .unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    };
    assert!(send("wrong-token-of-some-length").starts_with("HTTP/1.1 401"));
    assert!(send(TOKEN).starts_with("HTTP/1.1 202"));
    assert!(send(TOKEN).starts_with("HTTP/1.1 200"));
}

#[test]
fn a_secret_address_publishes_under_its_name_and_no_other_does() {
    let lab = Lab::new();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let mut config = lab.config();
    // The digest of "a-secret".
    let known = "b4d87524393b45e7793e23f192e6a85a10bae6fb2679e996a7acb8ca60b4c88d";
    config.hooks.insert("cms".into(), known.into());
    let publisher = Arc::new(Publisher::new(config, lab.secrets()).unwrap());
    let server = publisher.clone();
    thread::spawn(move || serve(server, listener).unwrap());
    let send = |path: &str| {
        let mut stream = TcpStream::connect(address).unwrap();
        write!(stream, "POST {path} HTTP/1.1\r\nContent-Length: 0\r\n\r\n").unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    };
    for wrong in [
        "/hooks/git?deploy=",
        "/hooks/git?deploy=another",
        "/hooks/git?deploy=a-secret&x",
        &format!("/hooks/git?deploy={known}"),
    ] {
        assert!(send(wrong).starts_with("HTTP/1.1 401"), "{wrong}");
    }
    assert!(send("/other/hooks/git?deploy=a-secret").starts_with("HTTP/1.1 404"));
    let reply = send("/hooks/git?deploy=a-secret");
    assert!(
        reply.starts_with("HTTP/1.1 202") && reply.ends_with("job 1"),
        "{reply}"
    );
}

#[test]
fn pages_written_by_hand_are_published_as_they_are_without_what_is_hidden() {
    let lab = Lab::new();
    let repo = lab.dir.join("repo");
    fs::write(repo.join("index.html"), "by hand").unwrap();
    fs::write(repo.join(".notes"), "for us").unwrap();
    fs::create_dir(repo.join("about")).unwrap();
    fs::write(repo.join("about/index.html"), "us").unwrap();
    fs::write(repo.join("about/.env"), "KEY=canary").unwrap();
    fs::create_dir_all(repo.join("about/team/.drafts")).unwrap();
    fs::write(repo.join("about/team/.drafts/next.html"), "not yet").unwrap();
    fs::write(repo.join("about/team/index.html"), "them").unwrap();
    let commit = lab.commit("exit 9", "one");
    let publish = |commit: &str| {
        let mut config = lab.config();
        config.build = Vec::new();
        let publisher = Publisher::new(config, lab.secrets()).unwrap();
        publish_commit(&publisher, commit)
    };
    let (state, report) = publish(&commit);
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert_eq!(lab.live(), "by hand");
    let current = lab.dir.join("root/current");
    assert!(current.join("about/index.html").exists());
    assert!(current.join("about/team/index.html").exists());
    for hidden in [".notes", ".git", "about/.env", "about/team/.drafts"] {
        assert!(!current.join(hidden).exists(), "{hidden}");
    }

    fs::write(repo.join("package.json"), "{}").unwrap();
    let (state, report) = publish(&lab.commit("exit 9", "two"));
    assert_eq!(state, JobState::Failed, "{report}");
    assert!(report.contains("lock file"), "{report}");
    assert_eq!(lab.live(), "by hand");
}

#[test]
fn a_package_of_a_larger_repository_is_built_with_the_lock_file_above_it() {
    let lab = Lab::new();
    let (repo, tools) = (lab.dir.join("repo"), lab.dir.join("tools"));
    fs::create_dir_all(repo.join("apps/blog")).unwrap();
    fs::create_dir_all(&tools).unwrap();
    fs::write(repo.join("package.json"), "{}").unwrap();
    fs::write(repo.join("package-lock.json"), "{}").unwrap();
    fs::write(repo.join("apps/blog/package.json"), "{}").unwrap();
    // Says where it was called and with what, as npm would be.
    let npm = "#!/bin/sh\nmkdir -p \"$HOME/apps/blog/public\"\n\
        echo \"${PWD#\"$HOME\"} $*\" >> \"$HOME/apps/blog/public/index.html\"\n";
    fs::write(tools.join("npm"), npm).unwrap();
    fs::set_permissions(tools.join("npm"), fs::Permissions::from_mode(0o755)).unwrap();
    let commit = lab.commit("exit 9", "one");

    let mut config = lab.config();
    config.build = Vec::new();
    config.directory = "apps/blog".into();
    config.output = "public".into();
    config.script = Some("build:blog".into());
    let path = std::env::var("PATH").unwrap();
    let path = format!("{}:{path}", tools.display());
    config.environment.insert("PATH".into(), path);
    let publisher = Publisher::new(config, lab.secrets()).unwrap();
    publisher
        .accept(&Event::Git(commit.parse().unwrap()))
        .unwrap();
    let id = publisher.run_next().unwrap().unwrap();
    let (state, report) = publisher.job(id).unwrap();
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert_eq!(lab.live(), " ci\n/apps/blog run build:blog\n");
}

#[test]
fn the_secret_given_from_the_console_takes_the_place_of_the_one_of_the_host() {
    let lab = Lab::new();
    let secrets = lab.dir.join("secrets");
    fs::create_dir(&secrets).unwrap();
    fs::write(secrets.join("webhook"), "made-by-the-host-itself\n").unwrap();
    let webhook = || Secrets::load(&secrets).map(|secrets| secrets.webhook);
    assert_eq!(webhook().unwrap(), b"made-by-the-host-itself");
    fs::write(secrets.join("forge"), "#").unwrap();
    assert_eq!(webhook().unwrap(), b"made-by-the-host-itself");
    fs::write(secrets.join("forge"), "SECRET=given-from-the-console\n").unwrap();
    assert_eq!(webhook().unwrap(), b"given-from-the-console");
    fs::write(secrets.join("forge"), "SECRET=short\n").unwrap();
    assert_eq!(webhook().unwrap(), b"made-by-the-host-itself");
}

#[test]
fn old_releases_are_removed_but_never_the_live_one_or_the_one_before() {
    let lab = Lab::new();
    let mut commits = vec![lab.git(&["rev-parse", "HEAD"])];
    for page in ["two", "three", "four", "five"] {
        commits.push(lab.commit("mkdir dist && cp page dist/index.html", page));
    }
    let mut config = lab.config();
    config.keep_releases = 1;
    let publisher = Publisher::new(config, lab.secrets()).unwrap();
    for commit in &commits {
        publisher
            .accept(&Event::Git(commit.parse().unwrap()))
            .unwrap();
        publisher.run_next().unwrap();
    }
    let releases = lab.dir.join("root/releases");
    let kept: Vec<bool> = commits.iter().map(|c| releases.join(c).exists()).collect();
    assert_eq!(kept, [false, false, true, true, true]);
    assert_eq!(lab.live(), "five");
    nidril_static::rollback(&lab.dir.join("root")).unwrap();
    assert_eq!(lab.live(), "four");
}

/// Send one delivery with the given headers; return the status line.
fn deliver(address: SocketAddr, headers: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    write!(
        stream,
        "POST /hooks/git HTTP/1.1\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    reply.lines().next().unwrap_or_default().to_string()
}

#[test]
fn gitea_forgejo_and_gitlab_deliveries_are_held_to_the_same_rules() {
    let lab = Lab::new();
    let publisher = Arc::new(Publisher::new(lab.config(), lab.secrets()).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || serve(publisher, listener).map_err(|e| e.to_string()));
    let head = lab.git(&["rev-parse", "HEAD"]);

    // Gitea and Forgejo sign like GitHub, with a header of their own.
    let body = push("me/site", "main", &head);
    let bare = sign(SECRET, &body)
        .trim_start_matches("sha256=")
        .to_string();
    let forged = sign("another-secret-entirely", &body)
        .trim_start_matches("sha256=")
        .to_string();
    for name in ["X-Gitea-Signature", "X-Forgejo-Signature"] {
        let refused = deliver(address, &format!("{name}: {forged}\r\n"), &body);
        assert!(refused.contains("401"), "{name}: {refused}");
    }
    let accepted = deliver(address, &format!("X-Forgejo-Signature: {bare}\r\n"), &body);
    assert!(accepted.contains("202"), "{accepted}");
    let replayed = deliver(address, &format!("X-Gitea-Signature: {bare}\r\n"), &body);
    assert!(replayed.contains("200"), "{replayed}");

    let gitlab = |branch: &str, project: &str, token: &str| {
        let body = serde_json::json!({
            "ref": format!("refs/heads/{branch}"),
            "after": head,
            "project": { "path_with_namespace": project },
        })
        .to_string();
        deliver(address, &format!("X-Gitlab-Token: {token}\r\n"), &body)
    };
    assert!(gitlab("main", "me/site", "wrong-token-entirely").contains("401"));
    assert!(gitlab("other", "me/site", SECRET).contains("204"));
    assert!(gitlab("main", "me/elsewhere", SECRET).contains("204"));
    // The same commit is already queued: no second job.
    assert!(gitlab("main", "me/site", SECRET).contains("200"));
}

fn publish_commit(publisher: &Publisher, commit: &str) -> (JobState, String) {
    let (id, _) = publisher
        .accept(&Event::Git(commit.parse().unwrap()))
        .unwrap();
    publisher.run_next().unwrap();
    publisher.job(id).unwrap()
}

#[test]
fn a_push_outside_the_watched_paths_builds_nothing() {
    let lab = Lab::new();
    let repo = lab.dir.join("repo");
    fs::create_dir(repo.join("front")).unwrap();
    fs::create_dir(repo.join("back")).unwrap();
    let change = |file: &str, content: &str| {
        fs::write(repo.join(file), content).unwrap();
        lab.git(&["add", "-A"]);
        lab.git(&["commit", "--quiet", "-m", file]);
        lab.git(&["rev-parse", "HEAD"])
    };
    change("front/build.sh", "mkdir -p dist && cp page dist/index.html");
    let first = change("front/page", "front one");
    let mut config = lab.config();
    config.directory = "front".into();
    config.paths = vec!["front".into()];
    let publisher = Publisher::new(config, lab.secrets()).unwrap();
    assert_eq!(publish_commit(&publisher, &first).0, JobState::Succeeded);
    assert_eq!(lab.live(), "front one");

    let elsewhere = change("back/api", "two");
    let (state, report) = publish_commit(&publisher, &elsewhere);
    assert_eq!(state, JobState::Succeeded);
    assert!(report.contains("skipped="), "{report}");
    assert!(!lab.dir.join("root/releases").join(&elsewhere).exists());

    let again = change("front/page", "front two");
    assert_eq!(publish_commit(&publisher, &again).0, JobState::Succeeded);
    assert_eq!(lab.live(), "front two");
}

#[test]
fn a_directory_that_leaves_the_checkout_is_refused() {
    let lab = Lab::new();
    std::os::unix::fs::symlink(lab.dir.join("root"), lab.dir.join("repo/out")).unwrap();
    let commit = lab.commit("true", "one");
    for directory in ["out", ".."] {
        let mut config = lab.config();
        config.directory = directory.into();
        config.state = lab.dir.join(format!("state-{}", directory.len()));
        let publisher = Publisher::new(config, lab.secrets()).unwrap();
        let (state, report) = publish_commit(&publisher, &commit);
        assert_eq!(state, JobState::Failed, "{directory}");
        assert!(report.contains("leaves the checkout"), "{report}");
    }
}

#[test]
fn a_branch_moved_during_the_build_does_not_change_what_is_built() {
    let lab = Lab::new();
    let commit = lab.commit(
        "echo moved > ../../repo/page && \
         git -C ../../repo -c user.name=t -c user.email=t@example.invalid commit -qam moved && \
         mkdir -p dist && cp page dist/index.html",
        "approved",
    );
    let publisher = Publisher::new(lab.config(), lab.secrets()).unwrap();
    let (state, report) = publish_commit(&publisher, &commit);
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert_ne!(lab.git(&["rev-parse", "HEAD"]), commit);
    assert!(report.contains(&format!("commit={commit}")), "{report}");
    assert_eq!(lab.live(), "approved");
}

#[test]
fn a_repository_with_a_submodule_is_not_built() {
    let lab = Lab::new();
    fs::write(
        lab.dir.join("repo/.gitmodules"),
        "[submodule \"x\"]\n\tpath = x\n\turl = https://example.invalid/x\n",
    )
    .unwrap();
    let commit = lab.commit("mkdir -p dist && cp page dist/index.html", "one");
    let publisher = Publisher::new(lab.config(), lab.secrets()).unwrap();
    let (state, report) = publish_commit(&publisher, &commit);
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("submodules"), "{report}");
    assert!(!lab.dir.join("root/releases").join(&commit).exists());
}

#[test]
fn a_release_says_where_it_came_from_how_it_was_built_and_who_asked() {
    let lab = Lab::new();
    let commit = lab.git(&["rev-parse", "HEAD"]);
    let publisher = lab.publisher();
    let event = Event::Git(commit.parse().unwrap());
    let (id, _) = publisher.accept_by(&event, "git:ana").unwrap();
    publisher.run_next().unwrap();
    let (state, report) = publisher.job(id).unwrap();
    assert_eq!(state, JobState::Succeeded, "{report}");
    for line in [
        format!("commit={commit}"),
        "repository=me/site".into(),
        "initiator=git:ana".into(),
        "sha256=".into(),
        "build=".into(),
    ] {
        assert!(report.contains(&line), "{line}: {report}");
    }
    assert!(!report.contains(TOKEN) && !report.contains(READ));
}

#[test]
fn in_manual_mode_an_event_publishes_nothing_and_an_operator_can() {
    let lab = Lab::new();
    let commit = lab.git(&["rev-parse", "HEAD"]);
    let mut config = lab.config();
    config.manual = true;
    let publisher = Arc::new(Publisher::new(config, lab.secrets()).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let served = publisher.clone();
    thread::spawn(move || serve(served, listener).map_err(|e| e.to_string()));
    let body = push("me/site", "main", &commit);
    let header = format!("X-Hub-Signature-256: {}\r\n", sign(SECRET, &body));
    assert!(deliver(address, &header, &body).contains("204"));
    assert!(publisher.job(1).is_err());

    let event = Event::Git(commit.parse().unwrap());
    let (id, _) = publisher.accept_by(&event, "operator").unwrap();
    for _ in 0..100 {
        if publisher.job(id).unwrap().0 == JobState::Succeeded {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(publisher.job(id).unwrap().0, JobState::Succeeded);
    assert_eq!(lab.live(), "one");
}

#[test]
fn a_release_is_promoted_to_another_environment_without_building_it_again() {
    let staging = Lab::new();
    let commit = staging.git(&["rev-parse", "HEAD"]);
    let first = staging.publisher();
    let event = Event::Git(commit.parse().unwrap());
    let (built, _) = first.accept(&event).unwrap();
    first.run_next().unwrap();
    assert_eq!(first.job(built).unwrap().0, JobState::Succeeded);

    let production = Lab::new();
    let mut config = production.config();
    config.promote_from = Some(staging.dir.join("root"));
    config.build = vec!["false".into()];
    let second = Publisher::new(config, production.secrets()).unwrap();
    let (id, _) = second
        .accept_by(&Event::Promote(commit.parse().unwrap()), "operator")
        .unwrap();
    second.run_next().unwrap();
    let (state, report) = second.job(id).unwrap();
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert_eq!(production.live(), "one");
    assert!(report.contains(&format!("release={commit}")), "{report}");
    assert!(report.contains("promoted_from="), "{report}");
    let history = second.history().unwrap();
    assert_eq!((history.len(), history[0].0), (1, id));
}

#[test]
fn a_manual_policy_leaves_an_unserved_release_for_the_operator() {
    let lab = Lab::new();
    let commit = lab.git(&["rev-parse", "HEAD"]);
    let mut config = lab.config();
    config.manual_rollback = true;
    let publisher = Publisher::new(config, lab.secrets()).unwrap();
    *lab.mode.lock().unwrap() = Web::Wrong;
    let event = Event::Git(commit.parse().unwrap());
    let (id, _) = publisher.accept(&event).unwrap();
    publisher.run_next().unwrap();
    let (state, report) = publisher.job(id).unwrap();
    assert_eq!(state, JobState::Failed, "{report}");
    assert!(report.contains("left for an operator"), "{report}");
    assert_eq!(lab.live(), "one");
}

#[test]
fn a_release_that_fails_a_readiness_probe_is_rolled_back() {
    use nidril_publish::Probe;
    let lab = Lab::new();
    let first = lab.git(&["rev-parse", "HEAD"]);
    let publisher = lab.publisher();
    publisher
        .accept(&Event::Git(first.parse().unwrap()))
        .unwrap();
    publisher.run_next().unwrap();

    let second = lab.commit("mkdir -p dist && cp page dist/index.html", "two");
    let mut config = lab.config();
    config.readiness = vec![
        Probe::Tcp { address: lab.web },
        Probe::Http { path: "/".into() },
        Probe::Command {
            run: vec!["false".into()],
        },
    ];
    config.liveness = vec![Probe::Command {
        run: vec!["true".into()],
    }];
    let strict = Publisher::new(config.clone(), lab.secrets()).unwrap();
    let (id, _) = strict.accept(&Event::Git(second.parse().unwrap())).unwrap();
    strict.run_next().unwrap();
    let (state, report) = strict.job(id).unwrap();
    assert_eq!(state, JobState::Failed, "{report}");
    assert!(report.contains("readiness probe 3 failed"), "{report}");
    assert_eq!(lab.live(), "one");

    strict.alive().unwrap();
    config.probe_seconds = 1;
    config.liveness.push(Probe::Command {
        run: vec!["sleep".into(), "30".into()],
    });
    let slow = Publisher::new(config, lab.secrets()).unwrap();
    let said = slow.alive().unwrap_err().to_string();
    assert!(said.contains("liveness probe 2"), "{said}");
    assert_eq!(lab.live(), "one");
}

#[test]
fn an_env_file_is_previewed_masked_and_imported_whole_or_not_at_all() {
    use nidril_publish::import_secrets;
    use std::os::unix::fs::PermissionsExt;
    let lab = Lab::new();
    let dir = lab.dir.join("imported");
    fs::create_dir(&dir).unwrap();
    let mut config = lab.config();
    config.secret_environment = [("API_TOKEN", "api"), ("DB_PASSWORD", "db")]
        .map(|(name, file)| (name.to_string(), file.to_string()))
        .into();
    let good = "API_TOKEN=canary-aaaaaaaaaaaaaaaa\nDB_PASSWORD=canary-bbbbbbbbbbbbbbbb\n";

    for bad in [
        format!("{good}broken line\n"),
        format!("{good}OTHER=canary-cccccccccccccccc\n"),
        "API_TOKEN=canary-aaaaaaaaaaaaaaaa\nDB_PASSWORD=short\n".into(),
    ] {
        let said = import_secrets(&config, &dir, &bad, true).unwrap_err();
        assert!(!said.to_string().contains("canary"), "{said}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }
    let preview = import_secrets(&config, &dir, good, false).unwrap();
    assert!(preview.contains("API_TOKEN=******** new") && !preview.contains("canary"));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);

    let done = import_secrets(&config, &dir, good, true).unwrap();
    assert!(!done.contains("canary"));
    assert_eq!(
        fs::read_to_string(dir.join("db")).unwrap(),
        "canary-bbbbbbbbbbbbbbbb"
    );
    let mode = fs::metadata(dir.join("db")).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0);
}

#[test]
fn a_restarted_application_is_kept_only_if_it_answers() {
    let lab = Lab::new();
    let count = lab.dir.join("restarts");
    let path = lab.dir.join("config.json");
    lab.config();
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    // The "application" is healthy when the live page says so.
    let live = lab.dir.join("root/current/page");
    json["restart"] = serde_json::json!(["sh", "-c", format!("echo again >> {}", count.display())]);
    json["readiness"] = serde_json::json!([
        { "type": "command", "run": ["grep", "-q", "healthy", live] }
    ]);
    json["start_seconds"] = serde_json::json!(1);
    fs::write(&path, json.to_string()).unwrap();
    let publisher = Publisher::new(Config::load(&path).unwrap(), lab.secrets()).unwrap();
    let publish = |commit: &str| {
        let event = Event::Git(commit.parse().unwrap());
        let (id, _) = publisher.accept(&event).unwrap();
        publisher.run_next().unwrap();
        publisher.job(id).unwrap()
    };
    let script = "mkdir -p dist && cp page dist/page";

    let good = lab.commit(script, "healthy one");
    assert_eq!(publish(&good).0, JobState::Succeeded);
    let bad = lab.commit(script, "broken two");
    let (state, report) = publish(&bad);
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("readiness probe 1 failed"), "{report}");
    assert!(report.contains("is back and verified"), "{report}");
    assert_eq!(
        fs::read_to_string(lab.dir.join("root/current/page")).unwrap(),
        "healthy one"
    );
    // Started, restarted on the broken release, restarted on the old one.
    assert_eq!(fs::read_to_string(&count).unwrap().lines().count(), 3);

    json["readiness"] = serde_json::json!([]);
    fs::write(&path, json.to_string()).unwrap();
    assert!(Config::load(&path).is_err());
}

#[test]
fn a_branch_is_built_by_its_own_command_and_the_live_one_by_its_own() {
    let lab = Lab::new();
    let previews = lab.dir.join("previews");
    fs::create_dir(&previews).unwrap();
    let live = lab.commit("mkdir -p dist && cp page dist/index.html", "live");
    lab.git(&["checkout", "--quiet", "-b", "draft"]);
    let commit = lab.commit("mkdir -p dist && cp page dist/index.html", "draft");
    let mut config = lab.config();
    let told = |word: &str| {
        let script = format!("mkdir -p dist && echo {word} > dist/index.html");
        vec!["sh".to_string(), "-c".into(), script]
    };
    config.build = told("with-secrets");
    config.previews = Some(Previews {
        build: told("without"),
        root: previews.clone(),
        host: "preview.test".into(),
        max: 1,
        days: 30,
        run: Vec::new(),
        check: None,
        secure: false,
        separator: ".".into(),
    });
    let publisher = Publisher::new(config.clone(), lab.secrets()).unwrap();
    for (branch, after) in [("draft", &commit), (config.branch.as_str(), &live)] {
        let body = push("me/site", branch, after);
        let signed = sign(SECRET, &body);
        let event = Event::git(&config, &lab.secrets(), Some(&signed), &body).unwrap();
        publisher.accept(&event).unwrap();
        publisher.run_next().unwrap();
    }
    let page = |root: PathBuf| fs::read_to_string(root.join("current/index.html")).unwrap();
    assert_eq!(page(previews.join("draft")), "without\n");
    assert_eq!(page(lab.dir.join("root")), "with-secrets\n");
}

#[test]
fn a_pushed_branch_gets_its_own_preview_and_loses_it_when_deleted() {
    let lab = Lab::new();
    let previews = lab.dir.join("previews");
    fs::create_dir(&previews).unwrap();
    lab.git(&["checkout", "--quiet", "-b", "feat/x"]);
    let commit = lab.commit("mkdir -p dist && cp page dist/index.html", "draft");
    let mut config = lab.config();
    let body = push("me/site", "feat/x", &commit);
    let signed = sign(SECRET, &body);
    assert_eq!(
        Event::git(&config, &lab.secrets(), Some(&signed), &body),
        Err(Rejected::Ignored)
    );

    config.previews = Some(Previews {
        build: Vec::new(),
        root: previews.clone(),
        host: "preview.test".into(),
        max: 1,
        days: 30,
        run: Vec::new(),
        check: None,
        secure: false,
        separator: ".".into(),
    });
    let publisher = Publisher::new(config.clone(), lab.secrets()).unwrap();
    let ask = |branch: &str, after: &str| {
        let body = push("me/site", branch, after);
        let signed = sign(SECRET, &body);
        let event = Event::git(&config, &lab.secrets(), Some(&signed), &body).unwrap();
        let (id, _) = publisher.accept(&event).unwrap();
        publisher.run_next().unwrap();
        publisher.job(id).unwrap()
    };

    let (state, report) = ask("feat/x", &commit);
    assert_eq!(state, JobState::Succeeded, "{report}");
    let shown: Vec<PathBuf> = fs::read_dir(&previews)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    let name = shown[0].file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with("feat-x-"), "{name}");
    let page = fs::read_to_string(shown[0].join("current/index.html")).unwrap();
    assert_eq!(page, "draft");
    // The live site is not touched.
    assert!(!lab.dir.join("root/current").exists());

    lab.git(&["branch", "feat/y"]);
    let (state, report) = ask("feat/y", &commit);
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("too many previews"), "{report}");

    let (state, report) = ask("feat/x", &"0".repeat(40));
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert_eq!(fs::read_dir(&previews).unwrap().count(), 0);
    // The forge is told what became of each, never of a branch that went.
    let told = publisher.statuses().unwrap();
    let lines: Vec<&str> = told.lines().collect();
    assert_eq!(lines.len(), 2, "{told}");
    assert!(lines[0].starts_with(&format!("{commit} failure feat-y-")));
    assert_eq!(lines[1], format!("{commit} success {name}.preview.test"));
}

#[test]
fn each_commit_is_told_once_as_its_latest_publication_left_it() {
    let lab = Lab::new();
    let good = lab.commit("mkdir -p dist && cp page dist/index.html", "one");
    let publisher = lab.publisher();
    assert_eq!(publisher.statuses().unwrap(), "");
    let (id, _) = publisher
        .accept(&Event::Git(good.parse().unwrap()))
        .unwrap();
    let waiting = format!("{good} pending live\n");
    assert_eq!(publisher.statuses().unwrap(), waiting);
    publisher.run_next().unwrap();
    let online = format!("{good} success live\n");
    assert_eq!(publisher.statuses().unwrap(), online);

    let bad = lab.commit("exit 1", "two");
    let (state, _) = publish_commit(&publisher, &bad);
    assert_eq!(state, JobState::Failed);
    let told = publisher.statuses().unwrap();
    assert_eq!(told, format!("{bad} failure live\n{online}"));

    // Tried again: the same line waits again. New content is no commit.
    publisher.retry(id + 1).unwrap();
    publisher.accept(&Event::Content("seed".into())).unwrap();
    let told = publisher.statuses().unwrap();
    assert_eq!(told, format!("{bad} pending live\n{online}"));
}

#[test]
fn a_branch_of_an_application_runs_beside_it_and_never_touches_it() {
    let lab = Lab::new();
    let previews = lab.dir.join("previews");
    fs::create_dir(&previews).unwrap();
    let calls = lab.dir.join("calls");
    let script = lab.dir.join("unit.sh");
    let said = format!("echo \"$*\" >>{}", calls.display());
    fs::write(&script, said).unwrap();
    let program = |word: &str| vec!["sh".into(), script.display().to_string(), word.into()];

    let mut config = lab.config();
    config.restart = program("live");
    config.start_seconds = 1;
    config.readiness = vec![Probe::Http { path: "/".into() }];
    let json = lab.dir.join("config.json");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&json).unwrap()).unwrap();
    value["restart"] = serde_json::json!(config.restart);
    value["readiness"] = serde_json::json!([{ "type": "http", "path": "/" }]);
    value["previews"] = serde_json::json!({ "root": previews, "host": "preview.test" });
    fs::write(&json, value.to_string()).unwrap();
    assert!(Config::load(&json).is_err());
    value["previews"]["run"] = serde_json::json!(program("branch"));
    value["previews"]["check"] = serde_json::json!(lab.web);
    fs::write(&json, value.to_string()).unwrap();
    assert!(Config::load(&json).is_ok());

    config.previews = Some(Previews {
        build: Vec::new(),
        root: previews.clone(),
        host: "preview.test".into(),
        max: 1,
        days: 30,
        run: program("branch"),
        check: Some(lab.web),
        secure: false,
        separator: ".".into(),
    });
    // Nobody answers there: a preview asks its own server.
    config.check = "127.0.0.1:1".parse().unwrap();
    let publisher = Publisher::new(config, lab.secrets()).unwrap();
    let ask = |event: Event| {
        let (id, _) = publisher.accept(&event).unwrap();
        publisher.run_next().unwrap();
        publisher.job(id).unwrap()
    };
    let asked = || fs::read_to_string(&calls).unwrap_or_default();
    let branch = |name: &str, commit: &str| Event::Preview {
        branch: name.into(),
        commit: commit.parse().unwrap(),
    };
    lab.git(&["checkout", "--quiet", "-b", "broken"]);
    let broken = lab.commit("exit 1", "broken");
    lab.git(&["checkout", "--quiet", "-b", "draft"]);
    let good = lab.commit("mkdir -p dist && cp page dist/index.html", "draft");

    // One that never worked leaves its place.
    let (state, report) = ask(branch("broken", &broken));
    assert_eq!(state, JobState::Failed, "{report}");
    assert_eq!(asked(), "branch stop broken\n");
    assert_eq!(fs::read_dir(&previews).unwrap().count(), 0);

    let (state, report) = ask(branch("draft", &good));
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert!(asked().ends_with("branch start draft\n"));

    // The next commit does not answer: the one before it is started again.
    let silent = lab.commit("mkdir -p dist && echo x > dist/other", "silent");
    *lab.mode.lock().unwrap() = Web::Follows;
    fs::write(
        &script,
        format!(
            "echo \"$*\" >>{}\n[ \"$(cat {}/draft/current/other 2>/dev/null)\" != x ]",
            calls.display(),
            previews.display()
        ),
    )
    .unwrap();
    let (state, report) = ask(branch("draft", &silent));
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("is back and verified"), "{report}");

    let (state, _) = ask(Event::Closed {
        branch: "draft".into(),
        seed: "a".repeat(64),
    });
    assert_eq!(state, JobState::Succeeded);
    assert!(asked().ends_with("branch stop draft\n"));
    assert_eq!(fs::read_dir(&previews).unwrap().count(), 0);
    assert!(!asked().contains("live") && !lab.dir.join("root/current").exists());
}

#[test]
fn a_preview_opens_to_a_link_or_a_token_until_it_expires_or_is_revoked() {
    let lab = Lab::new();
    let previews = lab.dir.join("previews");
    for name in ["draft", "other"] {
        fs::create_dir_all(previews.join(name).join("current")).unwrap();
    }
    let mut config = lab.config();
    config.previews = Some(Previews {
        build: Vec::new(),
        root: previews.clone(),
        host: "preview.test".into(),
        max: 5,
        days: 30,
        run: Vec::new(),
        check: None,
        secure: true,
        separator: ".".into(),
    });
    let publisher = Arc::new(Publisher::new(config.clone(), lab.secrets()).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let served = publisher.clone();
    thread::spawn(move || serve(served, listener).unwrap());
    let get = |path: &str, preview: &str, header: &str| {
        let mut stream = TcpStream::connect(address).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.0\r\nX-Nidril-Preview: {preview}\r\n{header}\r\n\r\n"
        )
        .unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    };
    let sees = |preview: &str, header: &str| {
        let reply = get("/access/check", preview, header);
        assert!(
            reply.contains(" 204 ") || reply.contains(" 403 "),
            "{reply}"
        );
        reply.contains(" 204 ")
    };
    let access = Access::new(&config);

    assert!(access.link("absent", 1, "me").is_err());
    assert!(access.link("../root", 1, "me").is_err());
    assert!(access.link("draft", 0, "me").is_err());
    assert!(access.link("draft", 24 * 31, "me").is_err());
    assert!(!sees("draft", "X-Nothing: 1"));
    assert!(!sees(
        "draft",
        &format!("X-Nidril-Cookie: {}", "0".repeat(64))
    ));

    let link = access.link("draft", 1, "me").unwrap();
    let (start, secret) = link.split_once("?token=").unwrap();
    assert_eq!(start, "https://draft.preview.test/.nidril/open");
    let given = format!("X-Nidril-Token: {secret}");
    assert!(get("/access/open", "other", &given).contains(" 403 "));
    let entered = get("/access/open?token=x", "draft", &given);
    assert!(
        entered.contains(" 303 ") && entered.contains("HttpOnly"),
        "{entered}"
    );
    assert!(entered.contains("; Secure"));
    let cookie = format!("X-Nidril-Cookie: {secret}");
    assert!(sees("draft", &cookie));
    // One preview only, and never as the token of a machine.
    assert!(!sees("other", &cookie) && !sees("draft", &given));

    let token = access.token(1, "me").unwrap();
    let machine = format!("X-Nidril-Token: {token}");
    assert!(sees("draft", &machine) && sees("other", &machine));
    assert!(!sees("draft", &format!("X-Nidril-Cookie: {token}")));

    // Nothing kept on the disk opens anything.
    for file in ["access.json", "access.log"] {
        let kept = fs::read_to_string(lab.dir.join("state").join(file)).unwrap();
        assert!(!kept.contains(secret) && !kept.contains(&token), "{file}");
    }

    // Its time has passed.
    let json = lab.dir.join("state/access.json");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&json).unwrap()).unwrap();
    let until = value["open"][0]["until"].clone();
    value["open"][0]["until"] = 1.into();
    fs::write(&json, value.to_string()).unwrap();
    assert!(!sees("draft", &cookie) && access.list().unwrap().len() == 1);
    value["open"][0]["until"] = until;
    fs::write(&json, value.to_string()).unwrap();
    assert!(sees("draft", &cookie));

    access.revoke(2, "you").unwrap();
    assert!(!sees("draft", &machine) && sees("draft", &cookie));
    assert!(access.revoke(2, "you").is_err());

    // Gone with its branch, even if another takes the name.
    let closed = Event::Closed {
        branch: "draft".into(),
        seed: "b".repeat(64),
    };
    publisher.accept(&closed).unwrap();
    for _ in 0..100 {
        if !previews.join("draft").exists() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    fs::create_dir_all(previews.join("draft/current")).unwrap();
    assert!(!sees("draft", &cookie));

    let log = access.log().unwrap();
    let told: Vec<&str> = log
        .lines()
        .map(|line| line.split_once(' ').unwrap().1)
        .collect();
    assert!(told[0].starts_with("opened 1 link preview=draft"), "{log}");
    assert!(told[0].ends_with("by=me") && told[1].starts_with("used 1 link"));
    assert!(told[2].starts_with("opened 2 token"));
    assert!(told[3].starts_with("revoked 2 token") && told[3].ends_with("by=you"));
    assert!(
        told[4].ends_with("by=preview-removed") && told.len() == 5,
        "{log}"
    );

    // An unreadable list opens nothing.
    access.token(1, "me").unwrap();
    fs::write(&json, "{").unwrap();
    assert!(!sees("draft", &machine));
}

#[test]
fn a_preview_without_a_push_for_too_long_goes_and_the_others_stay() {
    let lab = Lab::new();
    let previews = lab.dir.join("previews");
    for name in ["old", "new", "renewed"] {
        fs::create_dir_all(previews.join(name).join("releases/one")).unwrap();
        std::os::unix::fs::symlink("releases/one", previews.join(name).join("current")).unwrap();
    }
    let age = |name: &str, days: u32| {
        let link = previews.join(name).join("current");
        let status = Command::new("touch")
            .args(["-h", "-d", &format!("{days} days ago")])
            .arg(link)
            .status()
            .unwrap();
        assert!(status.success());
    };
    age("old", 31);
    age("renewed", 29);
    let mut config = lab.config();
    config.previews = Some(Previews {
        build: Vec::new(),
        root: previews.clone(),
        host: "preview.test".into(),
        max: 5,
        days: 30,
        run: Vec::new(),
        check: None,
        secure: false,
        separator: ".".into(),
    });
    let publisher = Publisher::new(config.clone(), lab.secrets()).unwrap();
    let access = Access::new(&config);
    access.link("old", 720, "me").unwrap();
    access.link("new", 720, "me").unwrap();
    publisher.expire().unwrap();
    publisher.expire().unwrap();
    let id = publisher.run_next().unwrap().unwrap();
    assert_eq!(publisher.job(id).unwrap().0, JobState::Succeeded);
    assert_eq!(publisher.run_next().unwrap(), None);
    let mut left: Vec<_> = fs::read_dir(&previews)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["new", "renewed"]);
    let open = access.list().unwrap();
    assert!(open.len() == 1 && open[0].contains("preview=new"));
}

/// Something that answers with the page of a release, when there is one.
fn answering(current: PathBuf) -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let page = fs::read_to_string(current.join("index.html")).unwrap_or_default();
            let status = if page.contains("broken") || page.is_empty() {
                "500 Error"
            } else {
                "200 OK"
            };
            let _ = stream.write_all(format!("HTTP/1.0 {status}\r\n\r\n{page}").as_bytes());
        }
    });
    address
}

/// An application whose releases are rolled out: the live one and the one beside
/// each answer by themselves, and what is asked of the system is written down.
struct Rolled {
    lab: Lab,
    stages: PathBuf,
    log: PathBuf,
    json: serde_json::Value,
}

impl Rolled {
    fn new(minutes: Option<u64>) -> Self {
        let lab = Lab::new();
        let stages = lab.dir.join("stages");
        for directory in ["stages", "desk/inbox", "desk/done"] {
            fs::create_dir_all(lab.dir.join(directory)).unwrap();
        }
        let beside = answering(stages.join("next/current"));
        let log = lab.dir.join("stages.log");
        let calls = lab.dir.join("calls");
        let call = |word: &str| {
            let said = format!("echo {word} $1 >> {}", calls.display());
            serde_json::json!(["sh", "-c", said, "sh"])
        };
        lab.config();
        let text = fs::read(lab.dir.join("config.json")).unwrap();
        let mut json: serde_json::Value = serde_json::from_slice(&text).unwrap();
        json["restart"] = call("live");
        json["start_seconds"] = 5.into();
        json["readiness"] = serde_json::json!([{ "type": "http", "path": "/" }]);
        json["stages"] = serde_json::json!({
            "steps": [10, 50, 100], "minutes": minutes, "root": stages,
            "run": call("beside"), "check": beside, "log": log, "desk": lab.dir.join("desk"),
        });
        Self {
            lab,
            stages,
            log,
            json,
        }
    }

    /// Its pages also stay on their release, each one called `past` once replaced.
    fn keeping(mut self) -> Self {
        let root = self.pages();
        fs::create_dir_all(&root).unwrap();
        let live = PathBuf::from(self.json["root"].as_str().unwrap());
        self.json["check"] = answering(live.join("current")).to_string().into();
        let said = format!("echo past $1 >> {}", self.lab.dir.join("calls").display());
        self.json["pages"] = serde_json::json!({
            "minutes": 30, "root": root, "run": ["sh", "-c", said, "sh"],
            "check": answering(root.join("past/current")), "desk": self.lab.dir.join("desk"),
        });
        self
    }

    fn without_stages(mut self) -> Self {
        self.json.as_object_mut().unwrap().remove("stages");
        self
    }

    fn pages(&self) -> PathBuf {
        self.lab.dir.join("pages")
    }

    /// The turn of the live release, and the one kept.
    fn turns(&self) -> (Vec<String>, Vec<String>) {
        let listed = |directory: &str| {
            fs::read_dir(self.pages().join(directory))
                .into_iter()
                .flatten()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect()
        };
        (listed("turn"), listed("open"))
    }

    fn load(&self) -> Result<Config, String> {
        let path = self.lab.dir.join("config.json");
        fs::write(&path, self.json.to_string()).unwrap();
        Config::load(&path).map_err(|e| e.to_string())
    }

    fn publisher(&self) -> Publisher {
        Publisher::new(self.load().unwrap(), self.lab.secrets()).unwrap()
    }

    fn page(&self, page: &str) -> String {
        self.lab
            .commit("mkdir -p dist && cp page dist/index.html", page)
    }

    fn open(&self) -> Vec<String> {
        let mut flags: Vec<String> = fs::read_dir(self.stages.join("open"))
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        flags.sort();
        flags
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.lab.dir.join("calls")).unwrap_or_default()
    }

    fn order(&self, event: &Event) -> (JobState, String) {
        let publisher = self.publisher();
        let id = publisher.order(event, "someone").unwrap();
        publisher.run_next().unwrap();
        publisher.job(id).unwrap()
    }
}

fn advance(release: &str, from: u8) -> Event {
    Event::Advance {
        release: release.parse().unwrap(),
        from,
    }
}

#[test]
fn a_release_goes_from_step_to_step_and_takes_the_place_of_the_live_one() {
    let rolled = Rolled::new(None);
    let publisher = rolled.publisher();
    // There is nobody to share the visitors with: the first one is live at once.
    let one = rolled.page("one");
    assert_eq!(publish_commit(&publisher, &one).0, JobState::Succeeded);
    assert_eq!(rolled.lab.live(), "one");
    assert!(rolled.open().is_empty());

    let two = rolled.page("two");
    let (state, report) = publish_commit(&publisher, &two);
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert!(
        report.contains(&format!("staged_release={two}")),
        "{report}"
    );
    assert!(report.ends_with("share=10"), "{report}");
    assert_eq!(rolled.lab.live(), "one");
    assert_eq!(rolled.open(), ["10"]);
    let told = publisher.rollout().unwrap();
    assert!(told.starts_with("state=open "), "{told}");
    for part in [
        format!("release={two}"),
        format!("previous={one}"),
        "share=10".into(),
        "then=50".into(),
        "held=none".into(),
    ] {
        assert!(told.split(' ').any(|word| word == part), "{part}: {told}");
    }

    // Asked from a page that is no longer true.
    assert!(publisher.order(&advance(&two, 50), "someone").is_err());
    assert!(publisher.order(&advance(&one, 10), "someone").is_err());

    assert_eq!(rolled.order(&advance(&two, 10)).0, JobState::Succeeded);
    assert_eq!(rolled.open(), ["10", "50"]);
    assert_eq!(rolled.lab.live(), "one");
    assert!(publisher.order(&advance(&two, 10), "someone").is_err());

    let (state, report) = rolled.order(&advance(&two, 50));
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert!(report.contains(&format!("\ncommit={two}")), "{report}");
    assert_eq!(rolled.lab.live(), "two");
    assert!(rolled.open().is_empty());
    assert_eq!(fs::read_dir(&rolled.stages).unwrap().count(), 0);
    assert!(publisher.rollout().unwrap().starts_with("state=idle "));
    assert!(rolled
        .calls()
        .ends_with("beside start\nlive\nbeside stop\n"));
}

#[test]
fn a_rollout_is_given_up_at_any_time_without_touching_the_live_release() {
    let rolled = Rolled::new(None);
    let publisher = rolled.publisher();
    let one = rolled.page("one");
    publish_commit(&publisher, &one);
    let restarts = rolled.calls().matches("live").count();
    let two = rolled.page("two");
    publish_commit(&publisher, &two);
    let builds = || {
        let state = fs::read_dir(rolled.lab.dir.join("state")).unwrap();
        state
            .filter(|entry| {
                let name = entry.as_ref().unwrap().file_name();
                name.to_string_lossy().ends_with(".log")
            })
            .count()
    };
    let built = builds();

    let give_up = Event::Abandon(two.parse().unwrap());
    let id = publisher.order(&give_up, "someone").unwrap();
    // The visitors are back before the job has run.
    assert!(rolled.open().is_empty());
    publisher.run_next().unwrap();
    let (state, report) = publisher.job(id).unwrap();
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert!(
        report.contains(&format!("everyone is back on {one}")),
        "{report}"
    );
    assert_eq!(rolled.lab.live(), "one");
    assert_eq!(rolled.calls().matches("live").count(), restarts);
    assert_eq!(builds(), built);
    assert!(publisher.order(&give_up, "someone").is_err());

    // The next one starts again from the live release.
    let three = rolled.page("three");
    publish_commit(&publisher, &three);
    assert_eq!(rolled.open(), ["10"]);
    // A newer one takes its place, and an older one delivered late does not.
    let four = rolled.page("four");
    publish_commit(&publisher, &four);
    assert!(publisher
        .rollout()
        .unwrap()
        .contains(&format!("release={four}")));
    let late = rolled.lab.git(&["rev-parse", "HEAD~2"]);
    let _ = publisher
        .accept(&Event::Git(late.parse().unwrap()))
        .unwrap();
    publisher.run_next().unwrap();
    assert!(publisher
        .rollout()
        .unwrap()
        .contains(&format!("release={four}")));
}

#[test]
fn a_release_that_does_not_answer_gets_no_visitor_and_goes_no_further() {
    let rolled = Rolled::new(None);
    let publisher = rolled.publisher();
    publish_commit(&publisher, &rolled.page("one"));
    let (state, report) = publish_commit(&publisher, &rolled.page("broken"));
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("nobody was sent to it"), "{report}");
    assert!(rolled.open().is_empty());
    assert_eq!(rolled.lab.live(), "one");

    let two = rolled.page("two");
    publish_commit(&publisher, &two);
    let page = rolled.stages.join("next/current/index.html");
    fs::write(&page, "broken").unwrap();
    let (state, report) = rolled.order(&advance(&two, 10));
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("its share stays 10"), "{report}");
    assert_eq!(rolled.open(), ["10"]);
    // It can be asked again once it answers.
    fs::write(&page, "two").unwrap();
    assert_eq!(rolled.order(&advance(&two, 10)).0, JobState::Succeeded);
}

#[test]
fn a_step_is_taken_after_its_delay_unless_the_new_release_fails_more() {
    let rolled = Rolled::new(Some(1));
    let publisher = rolled.publisher();
    publish_commit(&publisher, &rolled.page("one"));
    publish_commit(&publisher, &rolled.page("two"));
    let now = std::time::SystemTime::now();
    let age = |step: &str, seconds: u64| {
        let flag = fs::File::open(rolled.stages.join("open").join(step)).unwrap();
        flag.set_modified(now - Duration::from_secs(seconds))
            .unwrap();
    };
    publisher.progress().unwrap();
    assert_eq!(publisher.run_next().unwrap(), None);

    age("10", 90);
    let at = now.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    fs::write(
        &rolled.log,
        format!("{at}.0 live 200 0.010\n{at}.1 next 500 0.020\n{at}.2 next 200 0.040\n"),
    )
    .unwrap();
    let told = publisher.rollout().unwrap();
    assert!(
        told.contains("held=errors live=1,0,10,10 next=2,1,40,40"),
        "{told}"
    );
    publisher.progress().unwrap();
    assert_eq!(publisher.run_next().unwrap(), None);

    fs::write(&rolled.log, format!("{at}.1 next 200 0.020\n")).unwrap();
    publisher.progress().unwrap();
    assert!(publisher.run_next().unwrap().is_some());
    assert_eq!(rolled.open(), ["10", "50"]);
    // The delay starts again with each step.
    publisher.progress().unwrap();
    assert_eq!(publisher.run_next().unwrap(), None);
}

#[test]
fn the_console_asks_through_its_desk_and_only_what_is_known() {
    let rolled = Rolled::new(None);
    let publisher = rolled.publisher();
    publish_commit(&publisher, &rolled.page("one"));
    let two = rolled.page("two");
    publish_commit(&publisher, &two);
    let desk = rolled.lab.dir.join("desk");
    let ask = |id: &str, text: &str| {
        fs::write(desk.join("inbox").join(id), text).unwrap();
        publisher.attend().unwrap();
        fs::read_to_string(desk.join("done").join(id)).unwrap_or_default()
    };
    assert!(ask("1", &format!("advance shop {two} 50")).starts_with("failed\n"));
    assert!(ask("2", "publish").starts_with("failed\n"));
    std::os::unix::fs::symlink("/etc/hostname", desk.join("inbox/3")).unwrap();
    publisher.attend().unwrap();
    assert!(fs::read_to_string(desk.join("done/3"))
        .unwrap()
        .starts_with("failed\n"));
    assert!(ask("4", &format!("abandon shop {two}\n")).starts_with("ok\n"));
    assert!(rolled.open().is_empty());
    assert_eq!(fs::read_dir(desk.join("inbox")).unwrap().count(), 0);
    publisher.run_next().unwrap();
    publisher.tell().unwrap();
    assert!(fs::read_to_string(desk.join("status"))
        .unwrap()
        .starts_with("state=idle "));
}

#[test]
fn what_a_crash_leaves_of_a_rollout_is_removed() {
    let rolled = Rolled::new(None);
    let publisher = rolled.publisher();
    publish_commit(&publisher, &rolled.page("one"));
    publish_commit(&publisher, &rolled.page("two"));
    publisher.settle().unwrap();
    assert_eq!(rolled.open(), ["10"]);
    // Nobody is sent there any more: a copy is left running for nothing.
    fs::remove_dir_all(rolled.stages.join("open")).unwrap();
    publisher.settle().unwrap();
    assert_eq!(fs::read_dir(&rolled.stages).unwrap().count(), 0);
    assert_eq!(rolled.lab.live(), "one");
}

#[test]
fn steps_that_do_not_grow_up_to_everyone_are_refused() {
    let mut rolled = Rolled::new(None);
    assert!(rolled.load().is_ok());
    for steps in [
        serde_json::json!([]),
        serde_json::json!([100]),
        serde_json::json!([0, 100]),
        serde_json::json!([10, 50]),
        serde_json::json!([50, 10, 100]),
        serde_json::json!([10, 10, 100]),
    ] {
        rolled.json["stages"]["steps"] = steps.clone();
        assert!(rolled.load().is_err(), "{steps}");
    }
    rolled.json["stages"]["steps"] = serde_json::json!([10, 100]);
    rolled.json["stages"]["minutes"] = 0.into();
    assert!(rolled.load().is_err());
    rolled.json["stages"]["minutes"] = 5.into();
    assert!(rolled.load().is_ok());
    rolled.json["readiness"] = serde_json::json!([{ "type": "tcp", "address": "127.0.0.1:1" }]);
    assert!(rolled.load().is_err());
}

fn turn(live: &str, kept: &[&str]) -> (Vec<String>, Vec<String>) {
    let kept = kept.iter().map(|turn| turn.to_string()).collect();
    (vec![live.into()], kept)
}

#[test]
fn the_release_that_is_replaced_goes_on_for_the_pages_it_served() {
    let rolled = Rolled::new(None).without_stages().keeping();
    let publisher = rolled.publisher();
    let one = rolled.page("one");
    assert_eq!(publish_commit(&publisher, &one).0, JobState::Succeeded);
    assert_eq!(rolled.turns(), turn("0", &[]));
    assert!(publisher.kept().unwrap().starts_with("state=idle "));

    let two = rolled.page("two");
    let (state, report) = publish_commit(&publisher, &two);
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert_eq!(rolled.lab.live(), "two");
    assert_eq!(rolled.turns(), turn("1", &["0"]));
    let kept = fs::read_to_string(rolled.pages().join("past/current/index.html")).unwrap();
    assert_eq!(kept.trim(), "one");
    // The old one answers before the application restarts.
    assert!(rolled.calls().ends_with("past start\nlive\n"));
    let told = publisher.kept().unwrap();
    assert!(
        told.starts_with(&format!("state=kept release={one} until="))
            && told.contains("health=good"),
        "{told}"
    );
    publisher.tidy_pages().unwrap();
    assert_eq!(rolled.turns(), turn("1", &["0"]));

    // Only the last one is kept: older pages go to the live release.
    let three = rolled.page("three");
    publish_commit(&publisher, &three);
    assert_eq!(rolled.turns(), turn("2", &["1"]));
    assert!(publisher
        .kept()
        .unwrap()
        .contains(&format!("release={two}")));

    // Excluded at once, by whoever still sees it, then stopped.
    assert!(publisher.drop_pages(&one.parse().unwrap()).is_err());
    publisher.drop_pages(&two.parse().unwrap()).unwrap();
    assert_eq!(rolled.turns(), turn("2", &[]));
    assert!(publisher.drop_pages(&two.parse().unwrap()).is_err());
    publisher.tidy_pages().unwrap();
    assert!(rolled.calls().ends_with("past stop\n"));
    assert!(!rolled.pages().join("past").exists());
    assert_eq!(rolled.lab.live(), "three");
}

#[test]
fn a_release_that_fails_moves_no_page() {
    let rolled = Rolled::new(None).without_stages().keeping();
    let publisher = rolled.publisher();
    publish_commit(&publisher, &rolled.page("one"));
    publish_commit(&publisher, &rolled.page("two"));
    let (state, report) = publish_commit(&publisher, &rolled.page("broken"));
    assert_eq!(state, JobState::Failed, "{report}");
    assert_eq!(rolled.lab.live(), "two");
    // The same turn as before, and nothing left beside.
    assert_eq!(rolled.turns(), turn("1", &[]));
    assert!(!rolled.pages().join("past").exists());
}

#[test]
fn a_release_kept_too_long_or_by_a_crash_is_let_go() {
    let rolled = Rolled::new(None).without_stages().keeping();
    let publisher = rolled.publisher();
    publish_commit(&publisher, &rolled.page("one"));
    publish_commit(&publisher, &rolled.page("two"));
    let flag = fs::File::open(rolled.pages().join("open/0")).unwrap();
    let old = std::time::SystemTime::now() - Duration::from_secs(31 * 60);
    flag.set_modified(old).unwrap();
    publisher.tidy_pages().unwrap();
    assert_eq!(rolled.turns(), turn("1", &[]));
    assert!(!rolled.pages().join("past").exists());

    // Stopped once the new release was live, before its turn was told.
    publish_commit(&publisher, &rolled.page("three"));
    let turns = rolled.pages().join("turn");
    fs::rename(turns.join("2"), turns.join("1-all")).unwrap();
    fs::remove_file(rolled.pages().join("open/1")).unwrap();
    publisher.tidy_pages().unwrap();
    assert_eq!(rolled.turns(), turn("2", &["1"]));

    // Stopped before it was: the release is still the live one.
    fs::remove_dir_all(rolled.pages().join("past")).unwrap();
    fs::remove_file(rolled.pages().join("open/1")).unwrap();
    fs::rename(turns.join("2"), turns.join("2-all")).unwrap();
    publisher.tidy_pages().unwrap();
    assert_eq!(rolled.turns(), turn("2", &[]));
}

#[test]
fn pages_are_kept_once_a_release_shown_by_steps_is_live() {
    let rolled = Rolled::new(None).keeping();
    let publisher = rolled.publisher();
    publish_commit(&publisher, &rolled.page("one"));
    let two = rolled.page("two");
    publish_commit(&publisher, &two);
    assert_eq!(rolled.turns(), turn("0", &[]));
    assert_eq!(rolled.order(&advance(&two, 10)).0, JobState::Succeeded);
    assert_eq!(rolled.turns(), turn("0", &[]));
    assert_eq!(rolled.order(&advance(&two, 50)).0, JobState::Succeeded);
    assert_eq!(rolled.turns(), turn("1", &["0"]));
    assert!(rolled.open().is_empty());
}

#[test]
fn a_release_beside_leaves_the_copies_of_pages_once_and_for_the_live_one() {
    let mut rolled = Rolled::new(None).keeping();
    let root = rolled.lab.dir.join("copies");
    fs::create_dir_all(&root).unwrap();
    rolled.json["copies"] = serde_json::json!({
        "seconds": 60, "paths": ["/"], "root": root, "check": "127.0.0.1:1",
        "log": rolled.lab.dir.join("made.log"), "desk": rolled.lab.dir.join("desk"),
    });
    let publisher = rolled.publisher();
    let of = || fs::read_link(root.join("of")).unwrap();
    let one = rolled.page("one");
    publish_commit(&publisher, &one);
    let alone = of();

    // What is beside answers where another release may have answered before.
    let two = rolled.page("two");
    publish_commit(&publisher, &two);
    let shown = of();
    assert_ne!(shown, alone);
    assert!(shown.to_str().unwrap().contains(&one), "{shown:?}");
    publisher.tidy_copies().unwrap();
    assert_eq!(of(), shown, "the copies just made were left behind");

    rolled.order(&advance(&two, 10));
    assert_eq!(rolled.order(&advance(&two, 50)).0, JobState::Succeeded);
    let live = of();
    assert!(live.to_str().unwrap().contains(&two), "{live:?}");
    publisher.tidy_copies().unwrap();
    assert_eq!(of(), live);
}

#[test]
fn the_console_drops_an_old_release_and_reads_what_is_kept() {
    let rolled = Rolled::new(None).without_stages().keeping();
    let publisher = rolled.publisher();
    let one = rolled.page("one");
    publish_commit(&publisher, &one);
    publish_commit(&publisher, &rolled.page("two"));
    let desk = rolled.lab.dir.join("desk");
    publisher.tell().unwrap();
    let told = fs::read_to_string(desk.join("pages")).unwrap();
    assert!(told.contains(&format!("release={one}")), "{told}");
    assert!(!desk.join("status").exists());
    fs::write(desk.join("inbox/1-1"), format!("drop app {one}\n")).unwrap();
    fs::write(desk.join("inbox/1-2"), format!("abandon app {one}\n")).unwrap();
    publisher.attend().unwrap();
    let said = |name: &str| fs::read_to_string(desk.join("done").join(name)).unwrap();
    assert!(said("1-1").starts_with("ok\n"));
    assert!(said("1-2").starts_with("failed\n"));
    assert_eq!(rolled.turns(), turn("1", &[]));
}

#[test]
fn pages_that_cannot_be_kept_are_refused() {
    let mut rolled = Rolled::new(None).without_stages().keeping();
    assert!(rolled.load().is_ok());
    rolled.json["pages"]["minutes"] = 0.into();
    assert!(rolled.load().is_err());
    rolled.json["pages"]["minutes"] = 5.into();
    rolled.json["manual_rollback"] = true.into();
    assert!(rolled.load().is_err());
    rolled.json["manual_rollback"] = false.into();
    rolled.json["restart"] = serde_json::json!([]);
    assert!(rolled.load().is_err());
}

#[test]
fn who_reads_only_the_first_line_makes_no_failure() {
    let lab = Lab::new();
    lab.config();
    let file = lab.dir.join("config.json");
    let mut config: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    config["previews"] = serde_json::json!({
        "root": lab.dir.join("previews"),
        "host": "site.test",
    });
    fs::write(&file, config.to_string()).unwrap();
    let ask = |words: &[&str], output: Stdio| {
        Command::new(env!("CARGO_BIN_EXE_nidril-publish"))
            .arg("access")
            .arg(&file)
            .arg(&lab.dir)
            .args(words)
            .stdout(output)
            .output()
            .unwrap()
    };
    fs::create_dir_all(lab.dir.join("state")).unwrap();
    let made = ask(&["token"], Stdio::piped());
    assert!(made.status.success(), "{made:?}");
    assert!(!ask(&["list"], Stdio::piped()).stdout.is_empty());

    for words in [&["list"][..], &["log"], &["token"]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let told = ask(words, writer.into());
        let said = String::from_utf8_lossy(&told.stderr).into_owned();
        assert!(told.status.success() && said.is_empty(), "{words:?} {said}");
    }
}

/// What a web server in front would do: it notes what it is asked, and answers
/// what the page is worth at that time.
fn copying(answers: Arc<Mutex<String>>, asked: Arc<Mutex<Vec<String>>>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut line = String::new();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            reader.read_line(&mut line).unwrap();
            let path = line.split(' ').nth(1).unwrap().to_string();
            while reader.read_line(&mut line).unwrap() > 2 {}
            asked.lock().unwrap().push(path);
            let answer = answers.lock().unwrap().clone();
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    address
}

#[test]
fn copies_of_pages_belong_to_a_release_and_are_made_again_when_asked() {
    let lab = Lab::new();
    let (root, desk) = (lab.dir.join("copies"), lab.dir.join("desk"));
    for directory in [&root, &desk.join("inbox"), &desk.join("done")] {
        fs::create_dir_all(directory).unwrap();
    }
    let log = lab.dir.join("made.log");
    let good = "HTTP/1.1 200 OK\r\nCache-Control: s-maxage=60\r\n\r\nhi".to_string();
    let answers = Arc::new(Mutex::new(good.clone()));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut config = lab.config();
    config.copies = Some(Copies {
        seconds: 60,
        paths: vec!["/".into(), "/blog".into()],
        root: root.clone(),
        check: copying(answers.clone(), asked.clone()),
        log: log.clone(),
        desk: desk.clone(),
    });
    let publisher = Publisher::new(config, lab.secrets()).unwrap();
    let of = || fs::read_link(root.join("of")).unwrap();

    // Each release leaves the copies of the one before.
    publisher.tidy_copies().unwrap();
    assert!(of().to_str().unwrap().starts_with("epochs/none-"));
    let commit = lab.commit("mkdir -p dist && cp page dist/index.html", "one");
    publisher
        .accept(&Event::Git(commit.parse().unwrap()))
        .unwrap();
    publisher.run_next().unwrap();
    let first = of();
    assert!(!first.to_str().unwrap().contains("none"), "{first:?}");
    publisher.tidy_copies().unwrap();
    assert_eq!(of(), first, "nothing changed");
    let commit = lab.commit("mkdir -p dist && cp page dist/index.html", "two");
    publisher
        .accept(&Event::Git(commit.parse().unwrap()))
        .unwrap();
    publisher.run_next().unwrap();
    assert_ne!(of(), first);
    assert!(root.join(of()).is_dir());
    assert_eq!(fs::read_dir(root.join("epochs")).unwrap().count(), 2);

    // Only pages whose copies are kept are asked for.
    for refused in [
        "/blogger",
        "/other",
        "blog",
        "/blog/../admin",
        "/blog/a b",
        "/blog\r\nX: y",
        "",
        "//blog",
        "/blog#a",
    ] {
        assert!(
            publisher.ask_copies(&[refused.to_string()]).is_err(),
            "{refused}"
        );
    }
    assert!(publisher.ask_copies(&[]).is_err());
    assert!(publisher
        .ask_copies(&vec!["/blog".to_string(); 51])
        .is_err());
    assert!(publisher.make_copy().unwrap().is_none());
    for path in ["/", "/blog", "/blog", "/blog/a?b=1"] {
        publisher.ask_copies(&[path.to_string()]).unwrap();
    }
    while let Some((path, made)) = publisher.make_copy().unwrap() {
        made.unwrap_or_else(|e| panic!("{path}: {e}"));
    }
    let mut seen = asked.lock().unwrap().clone();
    seen.sort();
    assert_eq!(seen, ["/", "/blog", "/blog/a?b=1"], "once each");

    // What is not a page to keep is not said to be made.
    for answer in [
        "HTTP/1.1 502 Bad Gateway\r\n\r\n",
        "HTTP/1.1 200 OK\r\nCache-Control: private\r\n\r\nme",
        "HTTP/1.1 200 OK\r\nSet-Cookie: me=1\r\n\r\nme",
        "",
    ] {
        *answers.lock().unwrap() = answer.to_string();
        publisher.ask_copies(&["/blog".to_string()]).unwrap();
        let (_, made) = publisher.make_copy().unwrap().unwrap();
        assert!(made.is_err(), "{answer}");
    }

    // The last try of each page tells whether it is failing.
    assert!(publisher
        .told_copies()
        .unwrap()
        .starts_with("state=good seconds=60 made=0 failing=0 "));
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let lines = [
        format!("{}.1 502 /old", now - 9000),
        format!("{}.1 500 /blog/a?secret=1", now - 30),
        format!("{}.1 200 /blog/a", now - 20),
        format!("{}.1 200 /blog/b", now - 20),
        format!("{}.1 502, 502 /blog/b", now - 10),
        "nonsense".to_string(),
        format!("{}.1 - /blog/a", now - 5),
    ];
    fs::write(&log, lines.join("\n")).unwrap();
    let told = publisher.told_copies().unwrap();
    assert!(
        told.starts_with("state=failing seconds=60 made=2 failing=1 "),
        "{told}"
    );
    assert!(
        told.ends_with(&format!(" page=/blog/b status=502 since={}", now - 10)),
        "{told}"
    );

    // The console asks at the desk, a program by a call with its own token.
    fs::write(desk.join("inbox/1-1"), "refresh lab /blog/c\n").unwrap();
    fs::write(desk.join("inbox/1-2"), "refresh lab /other\n").unwrap();
    publisher.attend().unwrap();
    assert!(fs::read_to_string(desk.join("done/1-1"))
        .unwrap()
        .starts_with("ok"));
    assert!(fs::read_to_string(desk.join("done/1-2"))
        .unwrap()
        .starts_with("failed"));
    *answers.lock().unwrap() = good;
    asked.lock().unwrap().clear();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let served = Arc::new(publisher);
    thread::spawn(move || serve(served, listener));
    let call = |token: &str, body: &str| {
        let mut stream = TcpStream::connect(address).unwrap();
        let length = body.len();
        write!(stream, "POST /hooks/pages HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {length}\r\n\r\n{body}").unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply.split(' ').nth(1).unwrap().to_string()
    };
    let body = r#"{"paths":["/blog/d"]}"#;
    for token in ["", "wrong", TOKEN, SECRET] {
        assert_eq!(call(token, body), "401");
    }
    assert_eq!(call(REFRESH, "nonsense"), "400");
    assert_eq!(call(REFRESH, r#"{"paths":["/other"]}"#), "400");
    assert_eq!(call(REFRESH, body), "202");
    let limit = Instant::now() + Duration::from_secs(10);
    while asked.lock().unwrap().len() < 2 && Instant::now() < limit {
        thread::sleep(Duration::from_millis(50));
    }
    let mut seen = asked.lock().unwrap().clone();
    seen.sort();
    assert_eq!(seen, ["/blog/c", "/blog/d"]);
}

#[test]
fn publications_are_listed_with_their_times_and_the_end_of_their_journal() {
    use std::os::unix::fs::PermissionsExt;
    let lab = Lab::new();
    let board = lab.dir.join("builds");
    fs::create_dir(&board).unwrap();
    fs::write(board.join("log-99"), "of a publication that went").unwrap();
    let publisher = lab.publisher();
    let mut told = std::collections::BTreeSet::new();
    let good = lab.commit(
        "echo built && mkdir -p dist && cp page dist/index.html",
        "one",
    );
    let (id, _) = publisher
        .accept(&Event::Git(good.parse().unwrap()))
        .unwrap();
    publisher.note_builds(&board, &mut told).unwrap();
    let list = || fs::read_to_string(board.join("board")).unwrap();
    assert!(list().starts_with(&format!("{id} queued live {good} ")));
    assert!(list().ends_with(" - -\n"), "{}", list());
    assert!(told.is_empty() && !board.join("log-99").exists());

    publisher.run_next().unwrap();
    publisher.note_builds(&board, &mut told).unwrap();
    let words: Vec<String> = list().split_whitespace().map(String::from).collect();
    assert_eq!(words[1], "succeeded");
    let times: Vec<i64> = words[4..].iter().map(|at| at.parse().unwrap()).collect();
    assert_eq!(times.len(), 3);
    assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "{times:?}");
    let journal = board.join(format!("log-{id}"));
    assert!(fs::read_to_string(&journal).unwrap().contains("built"));
    let mode = fs::metadata(&journal).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640);

    // A long journal keeps its end, and says why it failed.
    let bad = lab.commit("seq 1 20000; exit 1", "two");
    let (state, _) = publish_commit(&publisher, &bad);
    assert_eq!(state, JobState::Failed);
    publisher.note_builds(&board, &mut told).unwrap();
    assert!(list().starts_with(&format!("{} failed live {bad} ", id + 1)));
    let text = fs::read_to_string(board.join(format!("log-{}", id + 1))).unwrap();
    assert!(text.contains("\n20000\n") && !text.contains("\n1\n") && text.len() < 20_000);
    assert!(text.contains("the build failed"), "{text}");
    assert_eq!(told.len(), 2);
}

#[test]
fn a_build_is_stopped_from_the_console_and_tried_again() {
    let lab = Lab::new();
    assert_eq!(
        lab.publish(&lab.git(&["rev-parse", "HEAD"])).0,
        JobState::Succeeded
    );
    let desk = lab.dir.join("desk");
    for directory in ["inbox", "done"] {
        fs::create_dir_all(desk.join(directory)).unwrap();
    }
    let mut config = lab.config();
    config.timeout_seconds = 60;
    config.desk = Some(desk.clone());
    let publisher = Arc::new(Publisher::new(config, lab.secrets()).unwrap());
    let asked = AtomicU64::new(1);
    let ask = |text: String| {
        let id = asked.fetch_add(1, Ordering::Relaxed).to_string();
        fs::write(desk.join("inbox").join(&id), text).unwrap();
        publisher.attend().unwrap();
        fs::read_to_string(desk.join("done").join(&id)).unwrap()
    };
    let accept = |commit: &str| {
        let event = Event::Git(commit.parse().unwrap());
        publisher.accept(&event).unwrap().0
    };

    let gate = lab.dir.join("gate");
    let begun = lab.dir.join("begun");
    let slow = lab.commit(
        &format!(
            "test -e {} || {{ touch {}; sleep 50; }}; mkdir dist && cp page dist/index.html",
            gate.display(),
            begun.display()
        ),
        "two",
    );
    let id = accept(&slow);
    let builder = publisher.clone();
    let started = Instant::now();
    let build = thread::spawn(move || builder.run_next().unwrap());
    while !begun.exists() {
        assert!(started.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(ask(format!("halt site {id}")), "ok\nasked to stop\n");
    build.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(30));
    let (state, report) = publisher.job(id).unwrap();
    assert_eq!(state, JobState::Cancelled);
    assert!(report.contains("stopped on request"), "{report}");
    assert_eq!(lab.live(), "one");
    assert!(ask(format!("halt site {id}")).starts_with("failed\n"));

    fs::write(&gate, "").unwrap();
    let again = ask(format!("rebuild site {id}"));
    assert!(again.starts_with("ok\nasked, job "), "{again}");
    assert_eq!(ask(format!("rebuild site {id}")), again);
    publisher.run_next().unwrap();
    assert_eq!(lab.live(), "two");

    let waiting = accept(&lab.commit("mkdir dist && cp page dist/index.html", "three"));
    assert_eq!(
        ask(format!("halt site {waiting}")),
        "ok\ntaken out of the queue\n"
    );
    assert_eq!(publisher.run_next().unwrap(), None);
    assert_eq!(lab.live(), "two");
    let done = accept(&slow);
    lab.commit("mkdir dist && cp page dist/index.html", "asked");
    assert!(ask("publish site".into()).starts_with("ok\nasked, job "));
    publisher.run_next().unwrap();
    assert_eq!(lab.live(), "asked");
    for wrong in ["halt site 999", "rebuild site 999", "halt site x"] {
        assert!(ask(wrong.into()).starts_with("failed\n"), "{wrong}");
    }
    assert!(ask(format!("rebuild site {}", done + 1)).starts_with("failed\n"));
}

#[test]
fn a_freeze_refuses_what_goes_live_with_its_reason_until_it_ends() {
    let lab = Lab::new();
    let publisher = Publisher::new(lab.config(), lab.secrets()).unwrap();
    let event = |commit: &str| Event::Git(commit.parse().unwrap());
    let accept = |event: &Event| publisher.accept(event).unwrap().0;
    let first = accept(&event(&lab.git(&["rev-parse", "HEAD"])));
    publisher.run_next().unwrap();
    assert_eq!(publisher.job(first).unwrap().0, JobState::Succeeded);

    let build = "mkdir dist && cp page dist/index.html";
    let waiting = accept(&event(&lab.commit(build, "two")));
    for (hours, reason) in [(0, "sales"), (721, "sales"), (1, " "), (1, "a\nb")] {
        assert!(publisher.freeze(hours, reason).is_err(), "{hours} {reason}");
    }
    assert!(publisher.frozen().unwrap().is_none());
    publisher.freeze(2, "sales week").unwrap();

    publisher.run_next().unwrap();
    let asked = [
        event(&lab.commit(build, "three")),
        Event::Content("7".into()),
        Event::Promote("a".repeat(40).parse().unwrap()),
    ];
    let refused: Vec<i64> = asked.iter().map(accept).collect();
    for id in refused.iter().chain([&waiting]) {
        let (state, report) = publisher.job(*id).unwrap();
        assert_eq!(state, JobState::Failed);
        assert!(report.contains("frozen: sales week"), "{report}");
        let again = publisher.retry(*id).unwrap_err().to_string();
        assert!(again.contains("sales week"), "{again}");
    }
    assert_eq!(publisher.run_next().unwrap(), None);
    assert_eq!(lab.live(), "one");

    let board = lab.dir.join("builds");
    fs::create_dir(&board).unwrap();
    publisher
        .note_builds(&board, &mut Default::default())
        .unwrap();
    let told = fs::read_to_string(board.join("board")).unwrap();
    let head: Vec<&str> = told.lines().next().unwrap().splitn(3, ' ').collect();
    assert_eq!((head[0], head[2]), ("frozen", "sales week"));

    let frozen = lab.config().state.join("frozen");
    fs::write(&frozen, "nothing readable").unwrap();
    assert!(publisher.retry(refused[0]).is_err());
    fs::write(&frozen, "1 long ago").unwrap();
    assert!(publisher.frozen().unwrap().is_none());
    publisher.freeze(1, "again").unwrap();
    publisher.thaw().unwrap();
    publisher.thaw().unwrap();
    let id = publisher.retry(refused[0]).unwrap();
    publisher.run_next().unwrap();
    assert_eq!(publisher.job(id).unwrap().0, JobState::Succeeded);
    assert_eq!(lab.live(), "three");
}

#[test]
fn a_variable_that_ended_or_was_revoked_refuses_what_is_new_and_nothing_else() {
    let lab = Lab::new();
    let ends = lab.dir.join("ends");
    let mut config = lab.config();
    config.ends = Some(ends.clone());
    let publisher = Publisher::new(config, lab.secrets()).unwrap();
    let build = "mkdir dist && cp page dist/index.html";
    let event = |commit: &str| Event::Git(commit.parse().unwrap());
    let accept = |event: &Event| publisher.accept(event).unwrap().0;
    accept(&event(&lab.git(&["rev-parse", "HEAD"])));
    publisher.run_next().unwrap();
    assert_eq!(lab.live(), "one", "without a word about it, all are good");

    fs::write(&ends, "TOKEN - 2999-01-01\nMAIL company 2999-01-01\n").unwrap();
    let good = accept(&event(&lab.commit(build, "two")));
    publisher.run_next().unwrap();
    assert_eq!(publisher.job(good).unwrap().0, JobState::Succeeded);
    assert_eq!(lab.live(), "two");

    let waiting = accept(&event(&lab.commit(build, "three")));
    let said = "the variable TOKEN ended on 2027-01-01: replace its value";
    fs::write(&ends, "TOKEN - 2027-01-01\n").unwrap();
    publisher.run_next().unwrap();
    let refused = [
        waiting,
        accept(&event(&lab.commit(build, "four"))),
        accept(&Event::Content("7".into())),
        accept(&Event::Promote("a".repeat(40).parse().unwrap())),
    ];
    for id in refused {
        let (state, report) = publisher.job(id).unwrap();
        assert_eq!(state, JobState::Failed);
        assert!(report.contains(said), "{report}");
        let again = publisher.retry(id).unwrap_err().to_string();
        assert!(again.contains(said), "{again}");
    }
    assert_eq!(publisher.run_next().unwrap(), None);
    assert_eq!(lab.live(), "two");

    fs::write(&ends, "MAIL company revoked\n").unwrap();
    let again = publisher.retry(refused[1]).unwrap_err().to_string();
    assert!(
        again.contains("the variable MAIL, given by company, was revoked"),
        "{again}"
    );
    for unreadable in ["TOKEN", "TOKEN - soon", "TOKEN - 2999-01-01 more"] {
        fs::write(&ends, unreadable).unwrap();
        assert!(publisher.retry(refused[1]).is_err(), "{unreadable}");
    }
    let root = lab.dir.join("root");
    nidril_static::rollback(&root).unwrap();
    assert_eq!(lab.live(), "one", "going back is not refused");

    fs::write(&ends, "").unwrap();
    publisher.retry(refused[1]).unwrap();
    publisher.run_next().unwrap();
    assert_eq!(lab.live(), "four");
}

#[test]
fn a_build_is_handed_to_what_isolates_it() {
    let lab = Lab::new();
    let apart = lab.dir.join("apart.sh");
    let script = "tree=$1; shift\n\"$@\" && echo \"$tree|$PWD\" > dist/index.html\n";
    fs::write(&apart, script).unwrap();
    let mut config = lab.config();
    config.isolate = vec!["sh".into(), apart.to_str().unwrap().into()];
    let publisher = Publisher::new(config, lab.secrets()).unwrap();
    let commit = lab.git(&["rev-parse", "HEAD"]);
    let (id, _) = publisher
        .accept(&Event::Git(commit.parse().unwrap()))
        .unwrap();
    assert_eq!(publisher.run_next().unwrap(), Some(id));
    let (state, told) = publisher.job(id).unwrap();
    assert_eq!(state, JobState::Succeeded, "{told}");
    let live = lab.live();
    let (tree, place) = live.trim().split_once('|').unwrap();
    assert!(tree.starts_with(fs::canonicalize(&lab.dir).unwrap().to_str().unwrap()));
    assert_eq!(tree, place);
}

#[test]
fn a_release_is_served_only_once_its_task_before_succeeded() {
    let lab = Lab::new();
    let mut config = lab.config();
    let root = lab.dir.join("before");
    let log = lab.dir.join("before.log");
    let task = lab.dir.join("task.sh");
    let script = format!(
        "cd {}/current\n{{ echo \"from $(cat index.html), live $(cat {}/current/index.html)\"; ! grep two index.html; }} > {} 2>&1\n",
        root.display(),
        config.root.display(),
        log.display()
    );
    fs::write(&task, script).unwrap();
    config.before = Some(Before {
        root: root.clone(),
        run: vec!["sh".into(), task.to_str().unwrap().into()],
        log,
        seconds: 5,
    });
    let publisher = Publisher::new(config, lab.secrets()).unwrap();
    let directory = lab.dir.join("board");
    fs::create_dir(&directory).unwrap();
    let journal = |id: i64| {
        publisher
            .note_builds(&directory, &mut Default::default())
            .unwrap();
        fs::read_to_string(directory.join(format!("log-{id}"))).unwrap()
    };
    let build = "mkdir dist && cp page dist/index.html";
    for (page, state, live) in [
        ("one", JobState::Succeeded, "one"),
        ("two", JobState::Failed, "one"),
        ("three", JobState::Succeeded, "three"),
    ] {
        let commit = lab.commit(build, page);
        let (id, _) = publisher
            .accept(&Event::Git(commit.parse().unwrap()))
            .unwrap();
        publisher.run_next().unwrap();
        let (ended, report) = publisher.job(id).unwrap();
        assert_eq!(ended, state, "{report}");
        assert_eq!(report.contains("nothing was replaced"), page == "two");
        assert_eq!(lab.live(), live);
        let told = journal(id);
        assert!(told.contains(&format!("from {page}, live ")), "{told}");
        assert!(!root.exists());
    }
}

#[test]
fn a_task_after_a_release_finds_it_served_and_its_failure_undoes_nothing() {
    let lab = Lab::new();
    let mut config = lab.config();
    let (log, task) = (lab.dir.join("after.log"), lab.dir.join("task.sh"));
    let script = format!(
        "{{ echo \"served $(cat {}/current/index.html)\"; ! grep two {}/current/index.html; }} > {} 2>&1\n",
        config.root.display(),
        config.root.display(),
        log.display()
    );
    fs::write(&task, script).unwrap();
    config.after = Some(After {
        run: vec!["sh".into(), task.to_str().unwrap().into()],
        log: log.clone(),
        seconds: 5,
    });
    let publisher = Publisher::new(config, lab.secrets()).unwrap();
    let publish = |commit: &str| {
        let event = Event::Git(commit.parse().unwrap());
        let (id, _) = publisher.accept(&event).unwrap();
        publisher.run_next().unwrap();
        publisher.job(id).unwrap()
    };
    let build = "mkdir dist && cp page dist/index.html";
    for (page, word) in [("one", "done"), ("two", "failed"), ("three", "done")] {
        let (ended, report) = publish(&lab.commit(build, page));
        assert_eq!(ended, JobState::Succeeded, "{report}");
        assert!(report.ends_with(&format!("\nafter={word}")), "{report}");
        assert_eq!(lab.live(), page);
        let told = fs::read_to_string(&log).unwrap();
        assert!(told.starts_with(&format!("served {page}")), "{told}");
    }
    fs::remove_file(&log).unwrap();
    let (ended, report) = publish(&lab.commit("exit 1", "four"));
    assert_eq!(ended, JobState::Failed);
    assert!(!report.contains("after="), "{report}");
    assert!(!log.exists());
}

#[test]
fn what_is_pushed_to_the_host_is_published_and_its_author_told() {
    let lab = Lab::new();
    let mut config = lab.config();
    let desk = lab.dir.join("desk");
    for part in ["inbox", "done"] {
        fs::create_dir_all(desk.join(part)).unwrap();
    }
    config.desk = Some(desk.clone());
    let publisher = Publisher::new(config, lab.secrets()).unwrap();
    let count = std::cell::Cell::new(0);
    let push = |who: &str, branch: &str, commit: &str| {
        count.set(count.get() + 1);
        let id = count.get().to_string();
        let text = format!("pushed site {who} {branch} {commit}\n");
        fs::write(desk.join("inbox").join(&id), text).unwrap();
        publisher.attend().unwrap();
        fs::read_to_string(desk.join("done").join(id)).unwrap()
    };
    let job = |said: &str| -> i64 { said.trim().rsplit(' ').next().unwrap().parse().unwrap() };
    let ended = |id: i64| fs::read_to_string(desk.join("done").join(format!("job-{id}"))).unwrap();

    let commit = lab.commit("mkdir dist && cp page dist/index.html", "mine");
    let said = push("ana", "main", &commit);
    assert!(said.starts_with("ok\nasked, job "), "{said}");
    publisher.run_next().unwrap();
    assert_eq!(lab.live(), "mine");
    assert_eq!(ended(job(&said)), "ok\n");
    let report = publisher.job(job(&said)).unwrap().1;
    assert!(
        report.contains("initiator=push:ana\nstate=committed"),
        "{report}"
    );
    assert!(push("ana", "main", &commit).contains("already"));

    fs::write(lab.dir.join("repo/page"), "folder").unwrap();
    lab.git(&["commit", "-qam", "As it is\n\nNidril-State: modified"]);
    let said = push("ana", "main", &lab.git(&["rev-parse", "HEAD"]));
    publisher.run_next().unwrap();
    assert_eq!(lab.live(), "folder");
    assert!(publisher
        .job(job(&said))
        .unwrap()
        .1
        .contains("state=modified"));

    let broken = push("ana", "main", &lab.commit("exit 3", "broken"));
    publisher.run_next().unwrap();
    assert!(ended(job(&broken)).starts_with("failed\n"));
    assert_eq!(lab.live(), "folder");

    for (who, branch) in [("ana", "other"), ("Ana", "main"), ("ana", "../x")] {
        assert!(
            push(who, branch, &commit).starts_with("failed\n"),
            "{branch}"
        );
    }
    publisher.freeze(1, "sales week").unwrap();
    let late = push(
        "ana",
        "main",
        &lab.commit("mkdir dist && cp page dist/index.html", "late"),
    );
    assert!(
        late.starts_with("failed\n") && late.contains("sales week"),
        "{late}"
    );
}

#[test]
fn a_build_reads_its_variables_and_a_preview_only_those_for_everyone() {
    let lab = Lab::new();
    let secrets = lab.dir.join("given");
    fs::create_dir_all(&secrets).unwrap();
    fs::write(secrets.join("webhook"), SECRET).unwrap();
    fs::write(
        secrets.join("build"),
        "VITE_API=https://api.test\nFEED_TOKEN=a-token-of-the-feed\n",
    )
    .unwrap();
    let load = || {
        Secrets::load(&secrets)
            .unwrap()
            .with_build(&lab.config(), &secrets)
            .unwrap()
    };
    let publish = |commit: &str| {
        let publisher = Publisher::new(lab.config(), load()).unwrap();
        publish_commit(&publisher, commit)
    };
    let told = "mkdir -p dist; echo \"$VITE_API ${FEED_TOKEN:+known}\" >dist/index.html";
    let (state, output) = publish(&lab.commit(told, "one"));
    assert_eq!(state, JobState::Succeeded, "{output}");
    let page = lab.dir.join("root/current/index.html");
    assert_eq!(
        fs::read_to_string(&page).unwrap(),
        "https://api.test known\n"
    );
    assert_eq!(load().public.len(), 1);

    let leaking = "mkdir -p dist; echo \"$FEED_TOKEN\" >dist/index.html";
    let (state, _) = publish(&lab.commit(leaking, "two"));
    assert_eq!(state, JobState::Failed);
    fs::write(secrets.join("build"), "#").unwrap();
    assert!(load().public.is_empty() && load().build.is_empty());
}

#[test]
fn a_private_repository_is_read_by_its_own_program_or_not_at_all() {
    use std::os::unix::fs::PermissionsExt;
    let lab = Lab::new();
    let commit = lab.git(&["rev-parse", "HEAD"]);
    let program = lab.dir.join("read");
    let source = format!("ssh://git@git.test{}", lab.dir.join("repo").display());
    let publisher = |script: &str| {
        fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let mut config = lab.config();
        config.source = source.clone();
        config.reader = Some(program.clone());
        Publisher::new(config, lab.secrets()).unwrap()
    };
    let refused = publisher("echo 'Host key verification failed.' >&2; exit 255");
    let (id, _) = refused
        .accept(&Event::Git(commit.parse().unwrap()))
        .unwrap();
    refused.run_next().unwrap();
    let (state, report) = refused.job(id).unwrap();
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("the repository was not read"), "{report}");
    assert_eq!(lab.live(), "");

    let allowed = publisher("for last; do :; done; eval \"$last\"");
    let id = allowed.retry(id).unwrap();
    allowed.run_next().unwrap();
    let (state, report) = allowed.job(id).unwrap();
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert_eq!(lab.live(), "one");
}

/// A site with a preview of `draft`, whose builds receive no secret.
struct Reviewed {
    lab: Lab,
    config: Config,
    secrets: Secrets,
}

impl Reviewed {
    fn new() -> Self {
        let lab = Lab::new();
        for directory in ["previews", "desk/inbox", "desk/done"] {
            fs::create_dir_all(lab.dir.join(directory)).unwrap();
        }
        let mut config = lab.config();
        config.desk = Some(lab.dir.join("desk"));
        config.previews = Some(Previews {
            build: Vec::new(),
            root: lab.dir.join("previews"),
            host: "preview.test".into(),
            max: 2,
            days: 30,
            run: Vec::new(),
            check: None,
            secure: false,
            separator: ".".into(),
        });
        let mut secrets = lab.secrets();
        secrets.build.clear();
        let reviewed = Self {
            lab,
            config,
            secrets,
        };
        let main = reviewed.lab.git(&["rev-parse", "HEAD"]);
        let (state, report) = reviewed.run(&Event::Git(main.parse().unwrap()));
        assert_eq!(state, JobState::Succeeded, "{report}");
        reviewed.lab.git(&["checkout", "--quiet", "-b", "draft"]);
        reviewed
    }

    fn publisher(&self) -> Publisher {
        Publisher::new(self.config.clone(), self.secrets.clone()).unwrap()
    }

    fn end(&self, id: i64) -> (JobState, String) {
        let publisher = self.publisher();
        assert_eq!(publisher.run_next().unwrap(), Some(id));
        publisher.job(id).unwrap()
    }

    fn run(&self, event: &Event) -> (JobState, String) {
        let (id, _) = self.publisher().accept(event).unwrap();
        self.end(id)
    }

    fn show(&self, commit: &str) -> (JobState, String) {
        self.run(&Event::Preview {
            branch: "draft".into(),
            commit: commit.parse().unwrap(),
        })
    }

    /// Build a page that no other build would make, and return its commit.
    fn page(&self, page: &str) -> String {
        let build = "mkdir -p dist && cp page dist/index.html && date +%N > dist/built";
        let commit = self.lab.commit(build, page);
        let (state, report) = self.show(&commit);
        assert_eq!(state, JobState::Succeeded, "{report}");
        commit
    }

    /// The commit, the digest and the state the console is told.
    fn told(&self) -> (String, String, String) {
        self.publisher().tell().unwrap();
        let told = fs::read_to_string(self.lab.dir.join("desk/previews")).unwrap();
        let words: Vec<&str> = told.split_whitespace().collect();
        assert_eq!((words.len(), words[0]), (4, "draft"), "{told}");
        (words[1].into(), words[2].into(), words[3].into())
    }

    fn order(&self, commit: &str, sealed: &str) -> Result<i64, String> {
        let (commit, sealed) = (commit.parse().unwrap(), sealed.parse().unwrap());
        self.publisher()
            .order_adoption("draft", &commit, &sealed, "ada")
            .map_err(|e| e.to_string())
    }
}

#[test]
fn what_a_preview_shows_goes_online_as_it_is() {
    let reviewed = Reviewed::new();
    let commit = reviewed.page("draft");
    let (held, sealed, state) = reviewed.told();
    assert_eq!((&held, state.as_str()), (&commit, "ready"));
    // Nothing goes online until someone asks.
    assert_eq!(reviewed.publisher().run_next().unwrap(), None);
    assert_eq!(reviewed.lab.live(), "one");

    let desk = reviewed.lab.dir.join("desk");
    let asked = format!("promote site draft {commit} {sealed}\n");
    fs::write(desk.join("inbox/1"), asked).unwrap();
    reviewed.publisher().attend().unwrap();
    let said = fs::read_to_string(desk.join("done/1")).unwrap();
    let id = said.trim().strip_prefix("ok\nasked, job ").unwrap();
    let (state, report) = reviewed.end(id.parse().unwrap());
    assert_eq!(state, JobState::Succeeded, "{report}");
    for line in [
        format!("commit={commit}"),
        format!("sha256={sealed}"),
        "preview=draft".into(),
        "initiator=console".into(),
    ] {
        assert!(report.lines().any(|one| one == line), "{line} in {report}");
    }
    assert_eq!(reviewed.lab.live(), "draft");
    let built = |root: &str| {
        let root = reviewed.lab.dir.join(root);
        fs::read_to_string(root.join("current/built")).unwrap()
    };
    assert_eq!(built("root"), built("previews/draft"));

    assert_eq!(reviewed.told().2, "online");
    let again = reviewed.order(&commit, &sealed).unwrap_err();
    assert!(again.contains("online already"), "{again}");
    // Merged without another commit: it is not built a second time.
    reviewed.lab.git(&["checkout", "--quiet", "main"]);
    reviewed
        .lab
        .git(&["merge", "--quiet", "--ff-only", "draft"]);
    let (state, report) = reviewed.run(&Event::Git(commit.parse().unwrap()));
    assert_eq!(state, JobState::Succeeded, "{report}");
    assert!(report.contains("skipped="), "{report}");
    assert_eq!(built("root"), built("previews/draft"));
}

#[test]
fn an_approval_falls_with_the_source_or_the_digest_it_was_given_for() {
    let reviewed = Reviewed::new();
    let commit = reviewed.page("draft");
    let (_, sealed, _) = reviewed.told();
    for (commit, sealed) in [(&"a".repeat(40), &sealed), (&commit, &"b".repeat(64))] {
        let refused = reviewed.order(commit, sealed).unwrap_err();
        assert!(refused.contains("no longer holds"), "{refused}");
    }

    // The bytes changed while the order waited its turn.
    let id = reviewed.order(&commit, &sealed).unwrap();
    let page = reviewed.lab.dir.join("previews/draft/current/index.html");
    fs::write(&page, "other").unwrap();
    let (state, report) = reviewed.end(id);
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("no longer holds"), "{report}");
    fs::write(&page, "draft").unwrap();

    // The branch moved, and its preview does not know yet.
    let next = reviewed.lab.commit("exit 1", "next");
    let id = reviewed.publisher().retry(id).unwrap();
    let (state, report) = reviewed.end(id);
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("its branch has moved"), "{report}");

    // Once it knows, the order is not even taken.
    assert_eq!(reviewed.show(&next).0, JobState::Failed);
    assert_eq!(reviewed.told().2, "moved");
    assert!(reviewed.order(&commit, &sealed).is_err());
    assert_eq!(reviewed.lab.live(), "one");
}

#[test]
fn a_preview_built_otherwise_than_production_is_refused_with_the_reason() {
    let mut reviewed = Reviewed::new();
    let commit = reviewed.page("draft");
    let (_, sealed, _) = reviewed.told();
    let refused = |reviewed: &Reviewed, state: &str, why: &str| {
        assert_eq!(reviewed.told().2, state);
        let said = reviewed.order(&commit, &sealed).unwrap_err();
        assert!(said.contains(why), "{said}");
    };

    let api = ("VITE_API".to_string(), "https://api.test".to_string());
    reviewed.secrets.public.extend([api]);
    refused(&reviewed, "settings", "public variables");
    reviewed.secrets.public.clear();

    let token = ("CMS_TOKEN".to_string(), READ.to_string());
    reviewed.secrets.build.extend([token]);
    refused(&reviewed, "variables", "that no preview has");
    reviewed.secrets.build.clear();

    reviewed.config.previews.as_mut().unwrap().build = vec!["true".into()];
    refused(&reviewed, "apart", "not built like");
    reviewed.config.previews.as_mut().unwrap().build.clear();

    reviewed.publisher().freeze(1, "sales week").unwrap();
    let said = reviewed.order(&commit, &sealed).unwrap_err();
    assert!(said.contains("sales week"), "{said}");
    reviewed.publisher().thaw().unwrap();
    assert!(reviewed.order(&commit, &sealed).is_ok());
}

#[test]
fn a_branch_merged_since_does_not_take_what_is_live_back() {
    let reviewed = Reviewed::new();
    let commit = reviewed.page("draft");
    let (_, sealed, _) = reviewed.told();
    let lab = &reviewed.lab;
    lab.git(&["checkout", "--quiet", "main"]);
    lab.git(&["merge", "--quiet", "--ff-only", "draft"]);
    let newer = lab.commit("mkdir -p dist && cp page dist/index.html", "newer");
    let (state, report) = reviewed.run(&Event::Git(newer.parse().unwrap()));
    assert_eq!(state, JobState::Succeeded, "{report}");
    let id = reviewed.order(&commit, &sealed).unwrap();
    let (state, report) = reviewed.end(id);
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("older than what is live"), "{report}");
    assert_eq!(reviewed.lab.live(), "newer");
}

#[test]
fn a_preview_that_does_not_answer_online_gives_its_place_back() {
    let mut reviewed = Reviewed::new();
    let commit = reviewed.page("draft");
    let (_, sealed, _) = reviewed.told();
    // What production expects of it, and its preview never had to give.
    let page = reviewed.lab.dir.join("root/current/index.html");
    let run = ["grep", "-q", "one", page.to_str().unwrap()];
    reviewed.config.readiness = vec![Probe::Command {
        run: run.map(String::from).to_vec(),
    }];
    let id = reviewed.order(&commit, &sealed).unwrap();
    let (state, report) = reviewed.end(id);
    assert_eq!(state, JobState::Failed);
    assert!(report.contains("is back and verified"), "{report}");
    assert_eq!(reviewed.lab.live(), "one");
}

#[test]
fn a_build_is_followed_step_by_step_and_its_secrets_never_reach_the_journal() {
    const CANARY: &str = "canary-3f9b1c77d2-of-the-feed";
    const KEY: &str = "-----BEGIN KEY-----\ncanary-of-several-lines\n-----END KEY-----";
    let lab = Lab::new();
    let board = lab.dir.join("builds");
    fs::create_dir(&board).unwrap();
    let mut secrets = lab.secrets();
    secrets.build.insert("FEED".into(), CANARY.into());
    secrets.build.insert("KEY".into(), KEY.into());
    let mut config = lab.config();
    config.timeout_seconds = 60;
    let publisher = Arc::new(Publisher::new(config, secrets).unwrap());
    let gate = |name: &str| lab.dir.join(name).display().to_string();
    // Half of the secret is written, and the rest comes later.
    let script = format!(
        "echo '-- install --'; sleep 2; echo '-- build --'; echo \"$KEY\"
         printf 'feed %s' \"$(printf %s \"$FEED\" | cut -c1-12)\"
         touch {}; while ! test -e {}; do sleep 0.1; done
         printf '%s\\n' \"$(printf %s \"$FEED\" | cut -c13-)\"
         seq 1 20000 | sed \"s/\\$/ $FEED/\"; exit 1",
        gate("half"),
        gate("go")
    );
    let commit = lab.commit(&script, "two");
    let (id, _) = publisher
        .accept(&Event::Git(commit.parse().unwrap()))
        .unwrap();
    let builder = publisher.clone();
    let build = thread::spawn(move || builder.run_next().unwrap());
    let journal = || {
        publisher
            .note_builds(&board, &mut Default::default())
            .unwrap();
        let text = fs::read_to_string(board.join(format!("log-{id}"))).unwrap();
        assert!(!text.contains("canary"), "{text}");
        text
    };
    let started = Instant::now();
    let mut seen = Vec::new();
    while !lab.dir.join("half").exists() {
        assert!(started.elapsed() < Duration::from_secs(30));
        seen.push(journal());
        thread::sleep(Duration::from_millis(50));
    }
    let is_installing = |text: &String| {
        let last = text.split("\n\n").next().unwrap().lines().last();
        last.is_some_and(|step| step.starts_with("step install ") && step.ends_with(" - running"))
    };
    assert!(seen.iter().any(is_installing), "{seen:?}");
    let half = journal();
    assert!(half.starts_with("journal running 0\nstep fetch "), "{half}");
    assert!(
        half.ends_with("-- build --\n[hidden]\n[hidden]\n[hidden]\n"),
        "{half}"
    );

    fs::write(lab.dir.join("go"), "").unwrap();
    build.join().unwrap();
    let text = journal();
    let (head, lines) = text.split_once("\n\n").unwrap();
    let steps: Vec<Vec<&str>> = head
        .lines()
        .skip(1)
        .map(|l| l.split(' ').collect())
        .collect();
    let names: Vec<&str> = steps.iter().map(|step| step[1]).collect();
    assert_eq!(names, ["fetch", "install", "build"]);
    let ends: Vec<&str> = steps.iter().map(|step| step[4]).collect();
    assert_eq!(ends, ["succeeded", "succeeded", "failed"]);
    assert!(
        steps.iter().all(|step| step[3].parse::<i64>().is_ok()),
        "{head}"
    );
    // What is left keeps the number its lines have in the whole.
    let first: usize = head
        .lines()
        .next()
        .unwrap()
        .split(' ')
        .next_back()
        .unwrap()
        .parse()
        .unwrap();
    let number: usize = lines.split(' ').next().unwrap().parse().unwrap();
    assert_eq!(first, 6 + number - 1);
    assert!(lines.starts_with(&format!("{number} [hidden]\n")));
    assert!(lines.contains("the build failed"));
}
