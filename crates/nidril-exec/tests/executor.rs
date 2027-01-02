use nidril_core::Revision;
use nidril_exec::{bind, request, Action, Executor, Refused, RequestError};
use nidril_static::{deploy, Policy};
use std::path::Path;
use std::process::{Command, Stdio};
use std::{
    fs,
    io::{Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixStream},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    thread,
};

static ID: AtomicU64 = AtomicU64::new(0);

fn revision(n: char) -> Revision {
    n.to_string().repeat(40).parse().unwrap()
}

struct Lab {
    base: PathBuf,
    root: PathBuf,
    socket: PathBuf,
}

impl Lab {
    fn new() -> Self {
        let base = std::env::temp_dir().join(format!(
            "nx-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        let (root, source) = (base.join("deploy"), base.join("dist"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir(&source).unwrap();
        for n in ['a', 'b'] {
            fs::write(source.join("index.html"), n.to_string()).unwrap();
            deploy(&root, &source, &revision(n), &Policy::default()).unwrap();
        }
        let socket = base.join("exec.sock");
        let listener = bind(&socket).unwrap();
        let executor = Executor::new([("blog".to_string(), root.clone())]).unwrap();
        thread::spawn(move || executor.serve(listener));
        Self { base, root, socket }
    }

    fn live(&self) -> String {
        fs::read_to_string(self.root.join("current/index.html")).unwrap()
    }

    fn raw(&self, line: &str) -> String {
        let mut stream = UnixStream::connect(&self.socket).unwrap();
        stream.write_all(line.as_bytes()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap_or_default();
        reply
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.base).unwrap();
    }
}

fn rollback(application: &str, from: char) -> Action {
    Action::Rollback {
        application: application.into(),
        from: revision(from),
    }
}

/// Written by another process: a file this one had open for writing can be
/// refused to run, "Text file busy", while a parallel test is starting a child.
fn program(path: &Path, text: impl AsRef<[u8]>) {
    let mut writer = Command::new("sh")
        .args(["-c", "cat > \"$0\" && chmod 700 \"$0\""])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    writer
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_ref())
        .unwrap();
    assert!(writer.wait().unwrap().success());
}

#[test]
fn status_reads_and_rollback_restores_a_declared_application() {
    let lab = Lab::new();
    let status = request(&lab.socket, &Action::Status("blog".into())).unwrap();
    assert!(status
        .unwrap()
        .starts_with(&format!("current={}", revision('b'))));
    assert_eq!(lab.live(), "b");
    let restored = request(&lab.socket, &rollback("blog", 'b')).unwrap();
    assert!(restored
        .unwrap()
        .starts_with(&format!("current={}", revision('a'))));
    assert_eq!(lab.live(), "a");
}

#[test]
fn repeating_a_rollback_does_not_bring_the_bad_release_back() {
    let lab = Lab::new();
    request(&lab.socket, &rollback("blog", 'b'))
        .unwrap()
        .unwrap();
    assert!(request(&lab.socket, &rollback("blog", 'b'))
        .unwrap()
        .is_err());
    assert_eq!(lab.live(), "a");
}

#[test]
fn a_request_whose_caller_left_is_not_executed() {
    let lab = Lab::new();
    let busy = UnixStream::connect(&lab.socket).unwrap();
    let mut left = UnixStream::connect(&lab.socket).unwrap();
    left.write_all(format!("{}\n", rollback("blog", 'b')).as_bytes())
        .unwrap();
    drop(left);
    drop(busy);
    let status = request(&lab.socket, &Action::Status("blog".into())).unwrap();
    assert!(status
        .unwrap()
        .starts_with(&format!("current={}", revision('b'))));
    assert_eq!(lab.live(), "b");
}

#[test]
fn anything_outside_the_list_or_the_perimeter_changes_nothing() {
    let lab = Lab::new();
    for line in [
        "sh -c id\n".to_string(),
        "rollback ../deploy\n".to_string(),
        "rollback /etc\n".to_string(),
        "rollback blog\n".to_string(),
        format!("rollback blog {}; id\n", revision('b')),
    ] {
        assert_eq!(lab.raw(&line), "failed\naction refused", "{line:?}");
    }
    let mut unterminated = UnixStream::connect(&lab.socket).unwrap();
    unterminated
        .write_all(rollback("blog", 'b').to_string().as_bytes())
        .unwrap();
    unterminated.shutdown(std::net::Shutdown::Write).unwrap();
    let mut reply = String::new();
    unterminated.read_to_string(&mut reply).unwrap();
    assert!(!reply.starts_with("ok"));
    assert!(!lab.raw(&"x".repeat(100)).starts_with("ok"));
    let unknown = request(&lab.socket, &rollback("other", 'b')).unwrap();
    assert_eq!(unknown, Err("unknown application".into()));
    assert_eq!(lab.live(), "b");
}

#[test]
fn a_socket_left_by_a_stopped_executor_is_replaced() {
    let lab = Lab::new();
    let path = lab.base.join("old.sock");
    drop(bind(&path).unwrap());
    // A child started by a parallel test holds a copy of the closed socket
    // until it runs its program: for that instant, it is still answering.
    let replaced = (0..200).any(|_| {
        bind(&path).is_ok() || {
            std::thread::sleep(std::time::Duration::from_millis(10));
            false
        }
    });
    assert!(replaced);
    let file = lab.base.join("plain");
    fs::write(&file, "keep").unwrap();
    assert!(bind(&file).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "keep");
}

#[test]
fn the_socket_is_closed_to_other_users_and_never_replaces_a_file() {
    let lab = Lab::new();
    let mode = fs::metadata(&lab.socket).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o660);
    assert!(bind(&lab.socket).is_err());
}

#[test]
fn an_unreachable_executor_is_reported_as_nothing_done() {
    let action = rollback("blog", 'b');
    let outcome = request(&PathBuf::from("/nonexistent/exec.sock"), &action);
    assert!(matches!(outcome, Err(RequestError::NotSent(_))));
}

#[test]
fn only_absolute_roots_and_plain_names_can_be_declared() {
    for (name, root) in [("Blog", "/srv/a"), ("../x", "/srv/a"), ("blog", "relative")] {
        let declared = Executor::new([(name.to_string(), PathBuf::from(root))]);
        assert!(matches!(declared, Err(Refused)), "{name} {root}");
    }
}

#[test]
fn only_a_declared_journal_is_read_and_secrets_in_it_are_masked() {
    let dir = std::env::temp_dir().join(format!("nidril-journal-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let reader = dir.join("journalctl");
    program(&reader, "#!/bin/sh\ni=0\nwhile [ $i -lt 200 ]; do echo \"line $i padding padding\"; i=$((i+1)); done\necho \"asked $*\"\necho 'Authorization: Bearer canary-9f2a'\n");
    let executor = Executor::new([])
        .unwrap()
        .journals(["nginx".to_string()])
        .unwrap()
        .journal_reader(reader);

    let shown = executor.execute(&"logs nginx".parse().unwrap()).unwrap();
    assert!(shown.contains("--unit nginx.service"), "{shown}");
    assert!(shown.ends_with("Authorization [hidden]"), "{shown}");
    assert!(!shown.contains("canary") && !shown.contains("line 0 "));
    assert!(shown.contains("line 199 ") && shown.len() <= 3500);
    assert!(executor.execute(&"logs sshd".parse().unwrap()).is_err());
    for text in ["logs ../etc", "logs nginx;id", "logs", "logs -f"] {
        assert!(
            text.parse::<Action>().is_err() || text == "logs -f",
            "{text}"
        );
    }
    assert!(executor
        .execute(&"logs -f".parse().unwrap_or(Action::Logs("-f".into())))
        .is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn kept_journals_are_searched_and_guessing_tells_nothing_of_a_secret() {
    let dir = std::env::temp_dir().join(format!("nidril-find-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("socket");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let served = std::thread::spawn(move || {
        let mut asked = Vec::new();
        for answer in [
            "ok\n1 connection Refused\n2 token=canary-9f2a refused\n",
            "ok\n2 token=canary-9f2a refused\n",
            "ok\n",
            "",
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            std::io::BufRead::read_line(
                &mut std::io::BufReader::new(stream.try_clone().unwrap()),
                &mut line,
            )
            .unwrap();
            std::io::Write::write_all(&mut stream, answer.as_bytes()).unwrap();
            asked.push(line);
        }
        asked
    });
    let executor = Executor::new([])
        .unwrap()
        .journals(["nginx".to_string()])
        .unwrap()
        .keeping(socket);
    let run = |text: &str| executor.execute(&text.parse().unwrap());

    assert_eq!(run("find nginx refused").unwrap(), "1 connection Refused");
    assert_eq!(run("find nginx canary-9f2a").unwrap(), "");
    assert_eq!(run("find nginx nothing").unwrap(), "");
    assert!(run("find nginx broken").is_err());
    assert!(run("find sshd refused").is_err());
    assert!(run("capabilities").unwrap().contains("\nfind=on"));
    assert!(Executor::new([])
        .unwrap()
        .journals(["nginx".to_string()])
        .unwrap()
        .execute(&"find nginx refused".parse().unwrap())
        .is_err());
    assert_eq!(served.join().unwrap()[0], "nginx refused\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn services_and_ports_are_described_without_their_environment() {
    let dir = std::env::temp_dir().join(format!("nidril-inspect-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let systemctl = dir.join("systemctl");
    program(&systemctl, "#!/bin/sh\necho ActiveState=active\necho Environment=KEY=canary-41\necho MemoryCurrent=1024\n");
    let head = "  sl  local_address rem_address   st\n";
    fs::write(
        dir.join("tcp"),
        format!("{head}   0: 00000000:01BB 00000000:0000 0A\n   1: 0100007F:1D4C 00000000:0000 0A\n   2: 0100007F:9999 0100007F:01BB 01\n"),
    )
    .unwrap();
    fs::write(dir.join("tcp6"), head).unwrap();
    let executor = Executor::new([])
        .unwrap()
        .journals(["nginx".to_string()])
        .unwrap()
        .doors(dir.join("doors"))
        .system(systemctl, dir.clone());
    let run = |text: &str| executor.execute(&text.parse().unwrap());

    assert_eq!(
        run("inspect nginx").unwrap(),
        "ActiveState=active\nMemoryCurrent=1024"
    );
    assert!(run("inspect sshd").is_err());
    assert_eq!(run("ports").unwrap(), "443 all addresses\n7500 one address");
    fs::write(
        dir.join("doors"),
        "held 443 traefik\nother line\nformer 127.0.0.1:8443\n",
    )
    .unwrap();
    assert_eq!(
        run("ports").unwrap(),
        "443 all addresses\n7500 one address\nheld 443 traefik\nformer 127.0.0.1:8443"
    );
    let told = run("capabilities").unwrap();
    assert!(told.contains("services=nginx") && told.contains("changes=rollback\n"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_report_is_shown_from_its_start_in_whole_lines() {
    let dir = std::env::temp_dir().join(format!("nidril-reports-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let line = "CVE-2020-8203 high 7.4 - lodash 4.17.15 4.17.19";
    let report = format!("scanned=1767225600\n{}", format!("{line}\n").repeat(200));
    fs::write(dir.join("shop"), report).unwrap();
    fs::write(dir.join("Not.A.Report"), "x").unwrap();
    let executor = Executor::new([]).unwrap().scanned(dir.clone());
    let run = |text: &str| executor.execute(&text.parse().unwrap());

    let told = run("vulnerabilities shop").unwrap();
    assert!(told.starts_with("scanned=1767225600\n") && told.len() < 4000);
    assert!(told.lines().skip(1).all(|shown| shown == line));
    assert!(run("vulnerabilities absent").is_err());
    assert!("vulnerabilities ../shop".parse::<Action>().is_err());
    assert!(run("capabilities").unwrap().ends_with("\nscanned=shop"));

    // Cut anywhere, a text in any language stays readable.
    fs::write(dir.join("wiki"), "<é\n".repeat(2000)).unwrap();
    let explained = Executor::new([]).unwrap().explained(dir.clone());
    let told = explained
        .execute(&"explanation wiki".parse().unwrap())
        .unwrap();
    assert!(told.len() > 3000 && told.lines().all(|line| line == "<é"));
    assert!(run("explanation wiki").is_err());

    fs::write(dir.join("status"), "tool=gatus\nshop up 12 100 60\n").unwrap();
    let probed = Executor::new([]).unwrap().probed(dir.clone());
    let asked = |text: &str| probed.execute(&text.parse().unwrap());
    assert_eq!(asked("probes").unwrap(), "tool=gatus\nshop up 12 100 60");
    assert!(asked("capabilities").unwrap().ends_with("\nprobes=on"));
    assert!(run("probes").is_err());

    fs::write(dir.join("status"), "at=1\nwww.example.org valid 9\n").unwrap();
    let certified = Executor::new([]).unwrap().certified(dir.clone());
    let asked = |text: &str| certified.execute(&text.parse().unwrap());
    assert_eq!(
        asked("certificates").unwrap(),
        "at=1\nwww.example.org valid 9"
    );
    assert!(asked("capabilities")
        .unwrap()
        .ends_with("\ncertificates=on"));
    assert!(run("certificates").is_err());

    fs::write(dir.join("status"), "at=1\npasswords bad sshd\n").unwrap();
    let audited = Executor::new([]).unwrap().audited(dir.clone());
    let asked = |text: &str| audited.execute(&text.parse().unwrap());
    assert_eq!(asked("audit").unwrap(), "at=1\npasswords bad sshd");
    assert!(asked("capabilities").unwrap().ends_with("\naudit=on"));
    assert!(run("audit").is_err());
    assert!("audit now".parse::<Action>().is_err());

    fs::write(dir.join("status"), "at=1\ndisk sda bad failing\n").unwrap();
    let watched = Executor::new([]).unwrap().with_disks(dir.clone());
    let asked = |text: &str| watched.execute(&text.parse().unwrap());
    assert_eq!(asked("disks").unwrap(), "at=1\ndisk sda bad failing");
    assert!(asked("capabilities").unwrap().ends_with("\ndisks=on"));
    assert!(run("disks").is_err());
    assert!("disks sda".parse::<Action>().is_err());
    let measured = Executor::new([]).unwrap().with_space(dir.clone());
    assert!(measured.execute(&"space".parse().unwrap()).is_ok());
    assert!(run("space").is_err());
    assert!("space /".parse::<Action>().is_err());

    fs::write(dir.join("status"), "at=1\naccount root 0 locked root yes\n").unwrap();
    let opened = Executor::new([]).unwrap().with_accounts(dir.clone());
    let asked = |text: &str| opened.execute(&text.parse().unwrap());
    assert_eq!(
        asked("accounts").unwrap(),
        "at=1\naccount root 0 locked root yes"
    );
    assert!(asked("capabilities").unwrap().ends_with("\naccounts=on"));
    assert!(run("accounts").is_err());
    assert!("accounts root".parse::<Action>().is_err());

    fs::write(
        dir.join("status"),
        "at=1\nitem ended node 20.1.0 2026-04-30 shop\n",
    )
    .unwrap();
    let dated = Executor::new([]).unwrap().with_support(dir.clone());
    let asked = |text: &str| dated.execute(&text.parse().unwrap());
    assert_eq!(
        asked("support").unwrap(),
        "at=1\nitem ended node 20.1.0 2026-04-30 shop"
    );
    assert!(asked("capabilities").unwrap().ends_with("\nsupport=on"));
    assert!(run("support").is_err());
    assert!("support node".parse::<Action>().is_err());

    let walled = Executor::new([]).unwrap().walled(dir.clone());
    assert!(walled.execute(&"firewall".parse().unwrap()).is_ok());
    assert!(run("firewall").is_err());

    let joined = Executor::new([]).unwrap().joined(dir.clone());
    assert!(joined.execute(&"signin".parse().unwrap()).is_ok());
    assert!(run("signin").is_err());

    let guarding = Executor::new([]).unwrap().guarding(dir.clone());
    assert!(guarding.execute(&"blocked".parse().unwrap()).is_ok());
    assert!(run("blocked").is_err());
    assert!(run("unblock 203.0.113.9").is_err());

    let watching = Executor::new([]).unwrap().watching(dir.clone());
    assert!(watching.execute(&"updates".parse().unwrap()).is_ok());
    assert!(run("updates").is_err());

    let measured = Executor::new([]).unwrap().measured(dir.clone());
    assert!(measured.execute(&"metrics".parse().unwrap()).is_ok());
    assert!(run("metrics").is_err());

    let visited = Executor::new([]).unwrap().visited(dir.clone());
    assert!(visited.execute(&"requests".parse().unwrap()).is_ok());
    assert!(run("requests").is_err());

    let saved = Executor::new([]).unwrap().saved(dir.clone());
    assert!(saved.execute(&"backups".parse().unwrap()).is_ok());
    assert!(run("backups").is_err());

    let without = Executor::new([]).unwrap();
    assert!(without
        .execute(&"vulnerabilities shop".parse().unwrap())
        .is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_scan_is_asked_for_without_waiting_for_its_end() {
    let dir = std::env::temp_dir().join(format!("nidril-scan-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let asked = dir.join("asked");
    let systemctl = dir.join("systemctl");
    program(
        &systemctl,
        format!("#!/bin/sh\necho \"$*\" >> {}\n", asked.display()),
    );
    let executor = Executor::new([])
        .unwrap()
        .managing(["nidril-scan", "nidril-backup-trial", "nginx"].map(String::from))
        .unwrap()
        .system(systemctl, dir.clone());
    let run = |text: &str| executor.execute(&text.parse().unwrap()).unwrap();
    assert_eq!(run("start nidril-scan"), "start nidril-scan: asked");
    assert_eq!(run("start nginx"), "start nginx: done");
    let trial = "start nidril-backup-trial";
    assert_eq!(run(trial), format!("{trial}: asked"));
    assert_eq!(
        fs::read_to_string(asked).unwrap(),
        "--no-ask-password --no-block start nidril-scan.service\n--no-ask-password start nginx.service\n--no-ask-password --no-block start nidril-backup-trial.service\n"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_a_managed_service_is_started_stopped_or_restarted() {
    let dir = std::env::temp_dir().join(format!("nidril-manage-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let asked = dir.join("asked");
    let systemctl = dir.join("systemctl");
    program(
        &systemctl,
        format!("#!/bin/sh\necho \"$*\" >> {}\n", asked.display()),
    );
    let executor = Executor::new([])
        .unwrap()
        .managing(["nginx".to_string()])
        .unwrap()
        .system(systemctl, dir.clone());
    for verb in ["start", "stop", "restart"] {
        let action = format!("{verb} nginx").parse().unwrap();
        executor.execute(&action).unwrap();
    }
    assert!(executor.execute(&"restart sshd".parse().unwrap()).is_err());
    for text in ["enable nginx", "restart nginx sshd", "restart ../x"] {
        assert!(text.parse::<Action>().is_err(), "{text}");
    }
    assert_eq!(
        fs::read_to_string(asked).unwrap(),
        "--no-ask-password start nginx.service\n--no-ask-password stop nginx.service\n--no-ask-password restart nginx.service\n"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_sealed_variable_is_passed_on_and_its_answer_told() {
    let dir = std::env::temp_dir().join(format!("nidril-set-{}", std::process::id()));
    for name in ["drafts", "inbox", "done"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    fs::write(dir.join("status"), "key=abc\napp shop\n").unwrap();
    let executor = Executor::new([]).unwrap().setting(dir.clone());
    let names = executor.execute(&"variables".parse().unwrap()).unwrap();
    assert!(names.starts_with("key=abc"));
    let host = dir.clone();
    let opener = thread::spawn(move || {
        for answer in ["ok\nwritten\n", "failed\nnot sealed for this\n"] {
            let request = loop {
                if let Some(Ok(entry)) = fs::read_dir(host.join("inbox")).unwrap().next() {
                    break entry;
                }
                thread::yield_now();
            };
            let content = fs::read_to_string(request.path()).unwrap();
            assert!(content.starts_with("set shop TOKEN "));
            fs::remove_file(request.path()).unwrap();
            fs::write(host.join("next"), answer).unwrap();
            fs::rename(
                host.join("next"),
                host.join("done").join(request.file_name()),
            )
            .unwrap();
        }
    });
    let set = format!("set shop TOKEN {}", "a".repeat(120));
    let action: Action = set.parse().unwrap();
    assert_eq!(action.to_string(), set);
    assert_eq!(nidril_exec::shown(&set), "set shop TOKEN …");
    assert_eq!(executor.execute(&action), Ok("written".into()));
    assert_eq!(executor.execute(&action), Err("not sealed for this".into()));
    opener.join().unwrap();

    let sealed = "a".repeat(120);
    let import = format!("import shop A,B_2 {}", "a".repeat(5442));
    assert_eq!(import.parse::<Action>().unwrap().to_string(), import);
    assert_eq!(nidril_exec::shown(&import), "import shop A,B_2 …");
    // Those of its previews take the right to deploy the application itself.
    for apart in [
        "shop@previews",
        "shop@forge",
        "shop@alerts",
        "shop@webhook",
        "shop@journals",
        "shop@traces",
        "shop@events",
        "shop@assistant",
    ] {
        let text = format!("set {apart} TOKEN {sealed}");
        match text.parse::<Action>().unwrap() {
            Action::Variable(variable) => {
                assert_eq!(variable.application(), "shop");
                assert_eq!(variable.to_string(), text);
            }
            other => panic!("{other}"),
        }
    }
    for right in [
        "until shop TOKEN 2027-02-28 never",
        "until shop TOKEN never 90",
        "until shop TOKEN never never",
        "revoke shop TOKEN",
    ] {
        match right.parse::<Action>().unwrap() {
            Action::Variable(variable) => {
                assert_eq!(variable.application(), "shop");
                assert_eq!(variable.to_string(), right);
            }
            other => panic!("{other}"),
        }
    }
    for wrong in [
        "until shop TOKEN",
        "until shop TOKEN 2027-02-28",
        "until shop TOKEN 2027-02-29 never",
        "until shop TOKEN tomorrow never",
        "until shop TOKEN never 0",
        "until shop TOKEN never 090",
        "until shop TOKEN never +90",
        "until shop TOKEN never 3651",
        "until shop A-B never 90",
        "until shop@previews TOKEN never 90",
        "until ../x TOKEN never 90",
        "revoke shop",
        "revoke shop TOKEN now",
        "revoke shop@forge TOKEN",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    let many: Vec<String> = (0..65).map(|n| format!("V{n}")).collect();
    for wrong in [
        format!("import shop A,A {sealed}"),
        format!("import shop A,,B {sealed}"),
        format!("import shop A,B- {sealed}"),
        format!("import ../x A,B {sealed}"),
        format!("import shop {} {sealed}", many.join(",")),
        format!("import shop A,B {}", "a".repeat(5443)),
        "import shop A,B".to_string(),
        "set shop TOKEN plain".to_string(),
        format!("set shop A-B {sealed}"),
        format!("set ../x TOKEN {sealed}"),
        format!("set shop TOKEN {}", "a".repeat(3000)),
        format!("set shop TOKEN {sealed}."),
        "unset shop".into(),
        format!("set shop@other TOKEN {sealed}"),
        format!("set @previews TOKEN {sealed}"),
        format!("set shop@previews@previews TOKEN {sealed}"),
        format!("set shop@forge@previews TOKEN {sealed}"),
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    assert!(Executor::new([]).unwrap().execute(&action).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn publications_are_read_by_application_and_their_journals_are_masked() {
    let root = std::env::temp_dir().join(format!("nidril-builds-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("board"), "2 failed live - 10 11 12\n").unwrap();
    fs::write(
        root.join("log-2"),
        "compiling\nTOKEN=abc\nthe build failed\n",
    )
    .unwrap();
    let executor = Executor::new([])
        .unwrap()
        .building(&format!("shop={}", root.display()))
        .unwrap();
    let run = |line: &str| executor.execute(&line.parse().unwrap());
    assert!(run("capabilities").unwrap().ends_with("\nbuilds=shop"));
    assert_eq!(run("builds shop").unwrap(), "2 failed live - 10 11 12");
    let journal = run("build shop 2").unwrap();
    assert!(journal.contains("compiling") && journal.ends_with("the build failed"));
    assert!(!journal.contains("abc"), "{journal}");
    assert!(run("build shop 3").unwrap_err().contains("no publication"));
    assert!(run("builds blog").is_err() && run("build blog 2").is_err());
    for bad in [
        "builds",
        "builds ../x",
        "build shop",
        "build shop ../board",
        "build shop -1",
        "build shop 1 -2",
        "build shop 1 2 3",
    ] {
        assert!(bad.parse::<Action>().is_err(), "{bad}");
    }
    for bad in ["shop", "shop=relative", "../x=/tmp"] {
        assert!(Executor::new([]).unwrap().building(bad).is_err(), "{bad}");
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_journal_is_read_on_by_slices_and_no_line_number_shows_a_secret() {
    const CANARY: &str = "canary-3f9b1c77d2";
    let root = std::env::temp_dir().join(format!("nidril-slices-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    // Secrets on lines of every length, so that answers end everywhere around them.
    let lines: Vec<String> = (0..400)
        .map(|n| match n % 3 {
            0 => format!("{n} FEED_TOKEN={CANARY}"),
            1 => format!("{n} {} password: {CANARY}", "é".repeat(n)),
            _ => format!("{n} compiled"),
        })
        .collect();
    let head = "journal running 1000\nstep fetch 10 12 succeeded\nstep build 12 - running\n";
    let file = format!("{head}\n{}\n", lines.join("\n"));
    fs::write(root.join("log-4"), file).unwrap();
    let executor = Executor::new([])
        .unwrap()
        .building(&format!("shop={}", root.display()))
        .unwrap();
    let read = |from: usize| {
        let action: Action = format!("build shop 4 {from}").parse().unwrap();
        assert_eq!(action.to_string(), format!("build shop 4 {from}"));
        let told = executor.execute(&action).unwrap();
        assert!(told.len() + "ok\n".len() < 4096, "{}", told.len());
        assert!(!told.contains(CANARY) && !told.contains("3f9b"), "{told}");
        let (head, text) = told.split_once("\n\n").unwrap();
        let value = |name: &str| -> usize {
            let line = head.lines().find_map(|line| line.strip_prefix(name));
            line.unwrap().parse().unwrap()
        };
        assert!(head.starts_with("state=running\n"));
        assert!(head.ends_with("step=fetch 10 12 succeeded\nstep=build 12 - running"));
        assert_eq!(value("last="), 1400);
        assert_eq!(text.lines().count(), value("next=") - value("from="));
        let numbers: Vec<usize> = text
            .lines()
            .map(|line| line.split(' ').next().unwrap().parse().unwrap())
            .collect();
        (value("from="), value("next="), numbers)
    };
    let (mut from, mut seen) = (0, Vec::new());
    loop {
        let (begun, next, numbers) = read(from);
        assert_eq!(begun, from.max(1000));
        seen.extend(numbers);
        if next == 1400 {
            break;
        }
        assert!(next > from);
        from = next;
    }
    assert_eq!(seen, (0..400).collect::<Vec<_>>());
    for from in 1000..1400 {
        read(from);
    }
    assert_eq!(read(usize::MAX), (1400, 1400, Vec::new()));
    let end = executor.execute(&"build shop 4".parse().unwrap()).unwrap();
    assert!(end.ends_with("399 FEED_TOKEN [hidden]") && !end.contains("journal running"));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_build_is_stopped_and_tried_again_by_its_own_publisher() {
    let root = std::env::temp_dir().join(format!("nidril-halt-{}", std::process::id()));
    for name in ["builds", "desk/drafts", "desk/inbox", "desk/done"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    let text = format!("shop={}", root.join("builds").display());
    let executor = Executor::new([]).unwrap().building(&text).unwrap();
    let host = root.join("desk");
    let publisher = thread::spawn(move || {
        for wanted in ["halt shop 41\n", "rebuild shop 41\n"] {
            let request = loop {
                if let Some(Ok(entry)) = fs::read_dir(host.join("inbox")).unwrap().next() {
                    break entry;
                }
                thread::yield_now();
            };
            assert_eq!(fs::read_to_string(request.path()).unwrap(), wanted);
            fs::remove_file(request.path()).unwrap();
            fs::write(host.join("next"), "ok\nasked\n").unwrap();
            fs::rename(
                host.join("next"),
                host.join("done").join(request.file_name()),
            )
            .unwrap();
        }
    });
    for text in ["halt shop 41", "rebuild shop 41"] {
        let action: Action = text.parse().unwrap();
        assert_eq!(action.to_string(), text);
        assert_eq!(executor.execute(&action), Ok("asked".into()));
    }
    publisher.join().unwrap();
    assert!(executor.execute(&"halt wiki 41".parse().unwrap()).is_err());
    for text in [
        "freeze shop 48 semaine des soldes, été",
        "thaw shop",
        "publish shop",
    ] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for wrong in [
        "freeze shop 48",
        "freeze shop 0 x",
        "freeze shop 721 x",
        "thaw",
        "publish",
        "publish shop main",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    let endless = format!("freeze shop 1 {}", "a".repeat(33));
    assert!(endless.parse::<Action>().is_err());
    for wrong in [
        "halt shop",
        "halt shop 041",
        "halt shop -1",
        "rebuild ../x 1",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn what_runs_already_is_listed_and_taken_over_only_where_a_service_does_it() {
    let dir = std::env::temp_dir().join(format!("nidril-found-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("status"),
        "at=1\ncontainer old docker up - - - - ready\n",
    )
    .unwrap();
    let ask = |executor: &Executor, text: &str| executor.execute(&text.parse().unwrap());
    let listed = Executor::new([]).unwrap().with_found(dir.clone(), false);
    assert!(ask(&listed, "found").unwrap().contains("container old"));
    let can = ask(&listed, "capabilities").unwrap();
    assert!(can.contains("\nfound=on") && !can.contains("adopt"));
    assert!(ask(&listed, "adopt docker old wiki").is_err());
    assert!(ask(&Executor::new([]).unwrap(), "found").is_err());
    let taking = Executor::new([]).unwrap().with_found(dir.clone(), true);
    assert!(ask(&taking, "capabilities").unwrap().contains("adopt"));

    let file = dir.join("declared.json");
    std::fs::write(
        &file,
        r#"{"apps":{"wiki":{"kind":"image","protected":true}}}"#,
    )
    .unwrap();
    let guarded = taking.declaring(file);
    let refused = ask(&guarded, "adopt docker old wiki").unwrap_err();
    assert!(refused.contains("protected"), "{refused}");
    assert!(!dir.join("inbox").exists());

    let asked = "adopt podman Old_wiki.1 wiki";
    assert_eq!(asked.parse::<Action>().unwrap().to_string(), asked);
    for refused in [
        "adopt docker old",
        "adopt lxc old wiki",
        "adopt docker -old wiki",
        "adopt docker old Wiki",
        "adopt docker old$(id) wiki",
        "adopt docker ../old wiki",
        "adopt docker old wiki more",
        "found old",
    ] {
        assert!(refused.parse::<Action>().is_err(), "{refused}");
    }
}

#[test]
fn a_preview_goes_online_by_its_commit_and_its_digest() {
    let root = std::env::temp_dir().join(format!("nidril-promote-{}", std::process::id()));
    for name in ["previews/draft", "previews/other", "desk"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    let (commit, sealed) = ("a".repeat(40), "b".repeat(64));
    for name in ["draft", "other"] {
        fs::write(root.join("previews").join(name).join("current"), "").unwrap();
    }
    let told = format!(
        "draft {commit} {sealed} ready\ngone {commit} {sealed} ready\nother {commit} {sealed} <b>\n"
    );
    fs::write(root.join("desk/previews"), told).unwrap();
    let text = format!("shop={}=https://*.test", root.join("previews").display());
    let executor = Executor::new([]).unwrap().previewing(&text).unwrap();
    let listed = executor.execute(&"previews".parse().unwrap()).unwrap();
    assert_eq!(
        listed,
        format!("shop draft https://draft.test\nshop other https://other.test\nversion shop draft {commit} {sealed} ready")
    );

    let order = format!("promote shop draft {commit} {sealed}");
    let action: Action = order.parse().unwrap();
    assert_eq!(action.to_string(), order);
    // Not on a host that publishes nothing of that name.
    assert!(executor.execute(&action).is_err());
    for wrong in [
        "promote shop draft".to_string(),
        format!("promote shop draft {commit}"),
        format!("promote shop draft {commit} {commit}"),
        format!("promote shop ../x {commit} {sealed}"),
        format!("promote ../x draft {commit} {sealed}"),
        format!("promote shop draft main {sealed}"),
        format!("{order} now"),
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(root).unwrap();
}
