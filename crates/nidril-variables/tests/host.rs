use nidril_variables::{
    file::{names, with, Style, MAX_VALUE},
    host::{key, Host},
    seal::{seal, HostKey},
    text,
};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::PathBuf,
};

/// 2027-01-02.
const TODAY: u64 = 20_820;

struct Lab(PathBuf);

impl Lab {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("nidril-variables-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for directory in [
            "base/inbox",
            "base/done",
            "shop",
            "wiki",
            "company",
            "staging",
        ] {
            fs::create_dir_all(root.join(directory)).unwrap();
        }
        let systemctl = root.join("systemctl");
        let script = format!(
            "#!/bin/sh\necho \"$*\" >>{}/calls\n[ \"$1\" != show ] || cat {}/state\n",
            root.display(),
            root.display()
        );
        fs::write(&systemctl, script).unwrap();
        fs::set_permissions(&systemctl, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(root.join("state"), "active\n").unwrap();
        // Stands for the vault: what it is given is one version, or nothing.
        let vault = root.join("vault");
        let script = format!(
            "#!/bin/sh\ncd {}\n[ \"$1\" = merge ] || {{ cat vault-names 2>/dev/null; exit 0; }}\nif [ -e sealed ]; then echo 'the vault refused it, nothing changed' >&2; exit 1; fi\ncat >>vault-given\necho >>vault-given\n",
            root.display()
        );
        fs::write(&vault, script).unwrap();
        fs::set_permissions(&vault, fs::Permissions::from_mode(0o755)).unwrap();
        Self(root)
    }

    fn host(&self) -> Host {
        let apps = serde_json::json!({
            "shop": { "file": self.0.join("shop/env"), "style": "raw", "ends": self.0.join("shop/ends"), "unit": "podman-shop.service" },
            "blog": { "file": self.0.join("shop/blog.env"), "style": "quoted", "unit": "nidril-site-blog.service", "publisher": "nidril-site-blog.service",
                "build": { "file": self.0.join("shop/blog-build.env"), "every": true } },
            "page": { "file": self.0.join("shop/page.env"), "style": "quoted", "unit": "page.service", "publisher": "nidril-ship-page.service", "vault": self.0.join("vault"),
                "build": { "file": self.0.join("shop/page-build.env"), "every": false } },
            "front": { "ends": self.0.join("shop/front-ends"), "file": self.0.join("shop/front.env"), "style": "quoted", "unit": "nidril-site-front.service", "publisher": "nidril-site-front.service",
                "known": { "VITE_URL": "https://base.test" }, "borrowed": { "VITE_KEY": { "owner": "shop", "from": "ANON_KEY" } },
                "together": self.0.join("shop/front-together.env"), "build": { "file": self.0.join("shop/front-build.env"), "every": true } },
            "company": { "file": self.0.join("company/env"), "style": "raw" },
            "staging": { "file": self.0.join("staging/env"), "style": "raw" },
            "wiki": { "file": self.0.join("wiki/env"), "style": "quoted", "ends": self.0.join("wiki/ends"), "unit": "wiki.service",
                "groups": ["company", "staging"], "together": self.0.join("wiki/together.env") },
            "till": { "ends": self.0.join("shop/till-ends"), "file": self.0.join("shop/till.env"), "style": "quoted", "unit": "till.service", "vault": self.0.join("vault") },
            "yard": { "file": self.0.join("shop/yard.env"), "style": "quoted", "unit": "yard.service", "vault": self.0.join("vault"), "outside": self.0.join("outside-names"),
                "groups": ["company"], "together": self.0.join("shop/yard-together.env") },
            "shop@previews": { "file": self.0.join("shop/previews.env"), "style": "quoted", "unit": "nidril-preview-shop@*.service" },
        });
        Host {
            apps: serde_json::from_value(apps).unwrap(),
            base: self.0.join("base"),
            key: key(&self.0.join("key")).unwrap(),
            systemctl: self.0.join("systemctl"),
            today: TODAY,
        }
    }

    fn ask(&self, id: &str, request: &str) -> String {
        fs::write(self.0.join("base/inbox").join(id), request).unwrap();
        self.host().run().unwrap();
        fs::read_to_string(self.0.join("base/done").join(id)).unwrap()
    }

    fn pass_to(&self, today: u64) {
        let mut host = self.host();
        host.today = today;
        host.run().unwrap();
    }

    fn sealed(&self, app: &str, name: &str, value: &str) -> String {
        let host = self.host();
        text::encode(&seal(host.key.public(), app, name, value.as_bytes()).unwrap())
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_default()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_value_opens_only_where_it_was_sealed_for() {
    let host = HostKey::generate().unwrap();
    let other = HostKey::generate().unwrap();
    let sealed = seal(host.public(), "shop", "TOKEN", b"canary").unwrap();
    assert_eq!(host.open("shop", "TOKEN", &sealed).unwrap(), b"canary");
    assert!(host.open("blog", "TOKEN", &sealed).is_err());
    assert!(host.open("shop", "OTHER", &sealed).is_err());
    assert!(other.open("shop", "TOKEN", &sealed).is_err());
    assert!(host.open("shop", "TOKEN", &sealed[..70]).is_err());
    for at in [0, 10, 70, sealed.len() - 1] {
        let mut changed = sealed.clone();
        changed[at] ^= 1;
        assert!(host.open("shop", "TOKEN", &changed).is_err(), "{at}");
    }
    assert_ne!(
        sealed,
        seal(host.public(), "shop", "TOKEN", b"canary").unwrap()
    );
    let again = HostKey::from_der(&host.to_der().unwrap()).unwrap();
    assert_eq!(again.public(), host.public());
}

#[test]
fn text_goes_both_ways_and_has_one_form() {
    for length in 0..70_u8 {
        let bytes: Vec<u8> = (0..length).map(|b| b.wrapping_mul(37)).collect();
        assert_eq!(text::decode(&text::encode(&bytes)).unwrap(), bytes);
    }
    assert_eq!(text::encode(&[0xfb, 0xff]), "-_8");
    for wrong in ["A", "-_9", "a b", "YQ=="] {
        assert_eq!(text::decode(wrong), None, "{wrong}");
    }
}

#[test]
fn one_name_changes_and_the_rest_stays() {
    let text = "# by hand\nA=1\nKEY='line\nB=not a name\n'\nA=2\nC=3\n";
    assert_eq!(names(text, Style::Quoted), ["A", "C", "KEY"]);
    assert_eq!(
        with(text, Style::Quoted, "A", Some("x y")).unwrap(),
        "# by hand\nA='x y'\nKEY='line\nB=not a name\n'\nC=3\n"
    );
    assert_eq!(
        with(text, Style::Quoted, "KEY", None).unwrap(),
        "# by hand\nA=1\nA=2\nC=3\n"
    );
    assert_eq!(
        with("", Style::Raw, "N", Some("it's $x")).unwrap(),
        "N=it's $x\n"
    );
    assert_eq!(
        with("", Style::Quoted, "N", Some("$x \"y\"")).unwrap(),
        "N='$x \"y\"'\n"
    );
    assert!(with("", Style::Quoted, "N", Some("it's")).is_err());
    assert!(with("", Style::Quoted, "N", Some("a b\\")).is_err());
    let long = "a".repeat(MAX_VALUE + 1);
    for value in ["a\nB=1", "a\r", "a\0", " a", long.as_str()] {
        assert!(with("", Style::Raw, "N", Some(value)).is_err());
    }
    for name in [
        "",
        "1A",
        "A-B",
        "A B",
        "PORT",
        "PATH",
        "COMPOSE_FILE",
        "DOCKER_HOST",
    ] {
        assert!(with("", Style::Raw, name, Some("1")).is_err(), "{name}");
    }
    assert!(with("A=1\n", Style::Raw, "B", None).is_err());
}

#[test]
fn a_request_is_written_answered_and_leaves_no_value_elsewhere() {
    let lab = Lab::new("set");
    let sealed = lab.sealed("shop", "TOKEN", "canary value");
    let answer = lab.ask("1-0", &format!("set shop TOKEN {sealed}\n"));
    assert!(answer.starts_with("ok\n"), "{answer}");
    assert_eq!(lab.read("shop/env"), "TOKEN=canary value\n");
    let mode = fs::metadata(lab.0.join("shop/env"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let status = lab.read("base/status");
    assert!(status.contains("\napp shop\nset shop TOKEN\n"), "{status}");
    assert!(!(status + &answer).contains("canary"));
    assert!(lab
        .read("calls")
        .contains("restart --no-block podman-shop.service"));
    assert_eq!(fs::read_dir(lab.0.join("base/inbox")).unwrap().count(), 0);

    assert!(lab.ask("2-0", "unset shop TOKEN\n").starts_with("ok\n"));
    assert_eq!(lab.read("shop/env"), "");
}

#[test]
fn what_is_wrong_is_refused_and_changes_nothing() {
    let lab = Lab::new("refused");
    fs::write(lab.0.join("shop/env"), "A=1\n").unwrap();
    let sealed = lab.sealed("shop", "TOKEN", "x");
    let lines = lab.sealed("shop", "TOKEN", "x\nPATH=/tmp");
    for (at, request) in [
        format!("set shop OTHER {sealed}"),
        format!("set blog TOKEN {sealed}"),
        format!("set shop TOKEN {lines}"),
        "set shop TOKEN AAAA".into(),
        "unset shop TOKEN".into(),
        "restart shop".into(),
        String::new(),
    ]
    .iter()
    .enumerate()
    {
        let answer = lab.ask(&format!("{at}-0"), request);
        assert!(answer.starts_with("failed\n"), "{request}: {answer}");
    }
    assert_eq!(lab.read("shop/env"), "A=1\n");
    assert!(!lab.read("calls").contains("restart"));
}

#[test]
fn a_link_is_not_followed_and_a_stopped_application_stays_stopped() {
    let lab = Lab::new("link");
    fs::write(lab.0.join("state"), "inactive\n").unwrap();
    let sealed = lab.sealed("shop", "TOKEN", "x");
    fs::write(lab.0.join("outside"), format!("set shop TOKEN {sealed}")).unwrap();
    symlink(lab.0.join("outside"), lab.0.join("base/inbox/1-0")).unwrap();
    lab.host().run().unwrap();
    assert!(lab.read("base/done/1-0").starts_with("failed\n"));
    assert!(lab.0.join("outside").exists());
    assert!(!lab.0.join("shop/env").exists());

    assert!(lab
        .ask("2-0", &format!("set shop TOKEN {sealed}"))
        .starts_with("ok\n"));
    assert!(!lab.read("calls").contains("restart"));
}

#[test]
fn an_import_is_taken_whole_or_not_at_all() {
    let lab = Lab::new("import");
    fs::write(lab.0.join("shop/env"), "# by hand\nA=old\nKEPT=1\n").unwrap();
    let sealed = lab.sealed("shop", "A,B,C", "new\ntwo words\n");
    let said = lab.ask("1-0", &format!("import shop A,B,C {sealed}\n"));
    assert!(said.starts_with("ok\n"), "{said}");
    let taken = "# by hand\nA=new\nKEPT=1\nB=two words\nC=\n";
    assert_eq!(lab.read("shop/env"), taken);
    assert!(lab.read("base/status").contains("set shop B"));
    assert_eq!(lab.read("calls").matches("restart").count(), 1);

    let many = vec!["x".repeat(61); 64].join("\n");
    let names: Vec<String> = (0..64).map(|n| format!("V{n}")).collect();
    let sealed = lab.sealed("shop", &names.join(","), &many);
    let said = lab.ask(
        "1-1",
        &format!("import shop {} {sealed}\n", names.join(",")),
    );
    assert!(said.starts_with("ok\n"), "{said}");
    fs::write(lab.0.join("shop/env"), taken).unwrap();

    for (id, names, sealed_names, values) in [
        ("2-0", "A,B", "A,B", "ok\n spaced"),
        ("2-1", "A,PORT", "A,PORT", "x\n1"),
        ("2-2", "A,B", "A,B", "one"),
        ("2-3", "A,B", "A,B", "one\ntwo\nthree"),
        ("2-4", "A,B", "B,A", "canary\ntwo"),
        ("2-5", "A,X-Y", "A,X-Y", "one\ntwo"),
    ] {
        let sealed = lab.sealed("shop", sealed_names, values);
        let said = lab.ask(id, &format!("import shop {names} {sealed}\n"));
        assert!(
            said.starts_with("failed\n") && !said.contains("canary"),
            "{said}"
        );
        assert_eq!(lab.read("shop/env"), taken, "{id}");
    }
}

#[test]
fn previews_have_their_own_variables_and_never_those_of_the_application() {
    let lab = Lab::new("previews");
    let real = lab.sealed("shop", "TOKEN", "real");
    assert!(lab
        .ask("1-0", &format!("set shop TOKEN {real}"))
        .starts_with("ok\n"));
    // What was sealed for one does not open for the other.
    let moved = lab.ask("2-0", &format!("set shop@previews TOKEN {real}"));
    assert!(moved.starts_with("failed\nnot sealed for"), "{moved}");
    assert_eq!(lab.read("shop/previews.env"), "");

    let trial = lab.sealed("shop@previews", "TOKEN", "trial");
    assert!(lab
        .ask("3-0", &format!("set shop TOKEN {trial}"))
        .starts_with("failed\n"));
    fs::write(lab.0.join("calls"), "").unwrap();
    assert!(lab
        .ask("4-0", &format!("set shop@previews TOKEN {trial}"))
        .starts_with("ok\n"));
    assert!(lab.read("shop/env").contains("real") && !lab.read("shop/env").contains("trial"));
    assert!(lab.read("shop/previews.env").contains("trial"));
    assert!(lab
        .read("base/status")
        .contains("set shop@previews TOKEN\n"));
    assert_eq!(
        lab.read("calls"),
        "try-restart --no-block nidril-preview-shop@*.service\n"
    );
}

#[test]
fn groups_are_given_in_order_and_its_own_value_prevails() {
    let lab = Lab::new("groups");
    let set = |id: &str, app: &str, name: &str, value: &str| {
        let sealed = lab.sealed(app, name, value);
        lab.ask(id, &format!("set {app} {name} {sealed}"))
    };
    for (id, app, name, value) in [
        ("1-0", "company", "MAIL", "mail.company"),
        ("2-0", "company", "ZONE", "company"),
        ("3-0", "staging", "ZONE", "staging zone"),
        ("4-0", "company", "OWN", "company"),
        ("5-0", "wiki", "OWN", "wiki"),
    ] {
        assert!(set(id, app, name, value).starts_with("ok\n"));
    }
    let together = lab.read("wiki/together.env");
    assert_eq!(
        together,
        "MAIL=mail.company\nZONE='staging zone'\nOWN=wiki\n"
    );
    let mode = fs::metadata(lab.0.join("wiki/together.env")).unwrap();
    assert_eq!(mode.permissions().mode() & 0o777, 0o600);
    // Those who did not ask for a group never have it.
    assert_eq!(lab.read("shop/env"), "");
    let status = lab.read("base/status");
    assert!(
        status.contains("group company\n")
            && status.contains("from wiki company\nfrom wiki staging\n")
    );
    assert!(!status.contains("staging zone") && !status.contains("mail.company"));

    // Nothing restarts when nothing changed, and only who takes the group otherwise.
    fs::write(lab.0.join("calls"), "").unwrap();
    lab.host().run().unwrap();
    assert_eq!(lab.read("calls"), "");
    assert!(set("6-0", "company", "MAIL", "other").starts_with("ok\n"));
    assert!(lab
        .read("calls")
        .contains("restart --no-block wiki.service"));
    assert!(!lab.read("calls").contains("podman-shop"));

    // Taken back, the value of the group shows again.
    assert!(lab.ask("7-0", "unset wiki OWN").starts_with("ok\n"));
    assert!(lab.read("wiki/together.env").contains("OWN=company\n"));
}

#[test]
fn a_group_takes_no_value_that_one_of_its_applications_cannot_read() {
    let lab = Lab::new("unread");
    let sealed = lab.sealed("company", "MOTTO", "it's ours");
    let answer = lab.ask("1-0", &format!("set company MOTTO {sealed}"));
    assert!(answer.starts_with("failed\nwiki: "), "{answer}");
    assert_eq!(lab.read("company/env"), "");
    // Written by hand, it is told, and the application keeps what it had.
    fs::write(lab.0.join("wiki/together.env"), "MAIL=before\n").unwrap();
    fs::write(lab.0.join("company/env"), "MOTTO=it's ours\n").unwrap();
    lab.host().run().unwrap();
    assert_eq!(lab.read("wiki/together.env"), "MAIL=before\n");
    assert!(lab.read("base/status").contains("apart wiki\n"));
    // Names the host decides are never taken from a group.
    fs::write(lab.0.join("company/env"), "PORT=1\nMAIL=now\n").unwrap();
    lab.host().run().unwrap();
    assert_eq!(lab.read("wiki/together.env"), "MAIL=now\n");
}

#[test]
fn a_variable_goes_to_the_vault_and_leaves_the_file() {
    let lab = Lab::new("vault");
    fs::write(lab.0.join("shop/till.env"), "KEY=old\nZONE=here\n").unwrap();
    let asked = format!("set till KEY {}", lab.sealed("till", "KEY", "new one"));
    assert!(lab.ask("1-1", &asked).starts_with("ok"));
    assert_eq!(lab.read("vault-given"), "{\"KEY\":\"new one\"}\n");
    assert_eq!(lab.read("shop/till.env"), "ZONE=here\n");
    // The vault restarts what reads it, and nobody else does.
    assert!(!lab
        .read("calls")
        .contains("restart --no-block till.service"));

    let sealed = lab.sealed("till", "ONE,ZONE", "1\n2");
    assert!(lab
        .ask("1-2", &format!("import till ONE,ZONE {sealed}"))
        .starts_with("ok"));
    assert!(lab
        .read("vault-given")
        .ends_with("{\"ONE\":\"1\",\"ZONE\":\"2\"}\n"));
    assert_eq!(lab.read("shop/till.env"), "");

    fs::write(lab.0.join("vault-names"), "KEY\nONE\nZONE\n").unwrap();
    assert!(lab.ask("1-3", "unset till KEY").starts_with("ok"));
    assert!(lab.read("vault-given").ends_with("{\"KEY\":null}\n"));
    assert!(lab.ask("1-4", "unset till NONE").starts_with("failed"));
    let status = lab.read("base/status");
    assert!(
        status.contains("vault till\nset till KEY\nset till ONE\nset till ZONE\n"),
        "{status}"
    );
    assert!(!status.contains("vault shop"), "{status}");
}

#[test]
fn names_given_by_another_store_are_told_apart() {
    let lab = Lab::new("outside");
    fs::write(lab.0.join("shop/yard.env"), "OWN=1\n").unwrap();
    fs::write(
        lab.0.join("outside-names"),
        "store team vault read\nname KEY\nname not-a-name\nodd\n",
    )
    .unwrap();
    lab.host().run().unwrap();
    let status = lab.read("base/status");
    assert!(
        status.contains("outside yard team vault read\ngiven yard KEY\n")
            && status.contains("set yard OWN\n"),
        "{status}"
    );
    assert!(!status.contains("not-a-name"), "{status}");
}

#[test]
fn what_the_vault_refuses_stays_where_it_was() {
    let lab = Lab::new("vault-refuses");
    fs::write(lab.0.join("shop/till.env"), "KEY=old\n").unwrap();
    fs::write(lab.0.join("sealed"), "").unwrap();
    let asked = format!("set till KEY {}", lab.sealed("till", "KEY", "new"));
    assert_eq!(
        lab.ask("1-1", &asked),
        "failed\nthe vault refused it, nothing changed\n"
    );
    assert_eq!(lab.read("shop/till.env"), "KEY=old\n");
    fs::remove_file(lab.0.join("sealed")).unwrap();
    // A value the application could not read never reaches the vault.
    let asked = format!("set till KEY {}", lab.sealed("till", "KEY", "it's"));
    assert!(lab.ask("1-2", &asked).starts_with("failed"));
    assert_eq!(lab.read("vault-given"), "");
}

#[test]
fn what_a_group_gives_still_restarts_an_application_of_the_vault() {
    let lab = Lab::new("vault-group");
    let asked = format!(
        "set company MAIL {}",
        lab.sealed("company", "MAIL", "mail.company")
    );
    assert!(lab.ask("1-1", &asked).starts_with("ok"));
    assert!(lab
        .read("calls")
        .contains("restart --no-block yard.service"));
    assert_eq!(lab.read("vault-given"), "");
}

#[test]
fn a_build_is_given_what_everyone_can_read_and_a_site_all_of_its_own() {
    let lab = Lab::new("builds");
    let set = |id: &str, app: &str, name: &str, value: &str| {
        let sealed = lab.sealed(app, name, value);
        let answer = lab.ask(id, &format!("set {app} {name} {sealed}"));
        assert!(answer.starts_with("ok\n"), "{answer}");
    };
    set("1-0", "page", "VITE_TITLE", "two words");
    set("2-0", "page", "TOKEN", "hidden");
    assert_eq!(lab.read("shop/page-build.env"), "VITE_TITLE=two words\n");
    assert!(lab.read("vault-given").contains("TOKEN"));
    assert!(!lab.read("vault-given").contains("two words"));
    assert_eq!(lab.read("shop/page.env"), "VITE_TITLE='two words'\n");
    assert!(lab
        .read("calls")
        .contains("restart --no-block page.service"));

    fs::write(lab.0.join("calls"), "").unwrap();
    set("3-0", "blog", "FEED_TOKEN", "hidden");
    set("4-0", "blog", "PUBLIC_API", "https://api.test");
    assert_eq!(
        lab.read("shop/blog-build.env"),
        "FEED_TOKEN=hidden\nPUBLIC_API=https://api.test\n"
    );
    // Its publisher is all there is, and is not cut while it publishes.
    assert!(!lab.read("calls").contains("restart --no-block"));
    let mode = fs::metadata(lab.0.join("shop/blog-build.env")).unwrap();
    assert_eq!(mode.permissions().mode() & 0o777, 0o600);
    let status = lab.read("base/status");
    assert!(status.contains("build blog every\n") && status.contains("build page public\n"));
    assert!(lab.ask("5-0", "unset blog FEED_TOKEN").starts_with("ok\n"));
    assert!(!lab.read("shop/blog-build.env").contains("FEED_TOKEN"));
}

#[test]
fn a_value_is_read_as_the_application_reads_it_or_left() {
    use nidril_variables::file::{read, Style};
    let text = "A=plain\nB='two words'\nC=\"said\"\nD=\"$HOME\"\nE='one\ntwo'\nF=a'b'\n# G=no\n";
    let given = read(text, Style::Quoted);
    let given: Vec<(&str, &str)> = given.iter().map(|(a, b)| (&**a, &**b)).collect();
    assert_eq!(given, [("A", "plain"), ("B", "two words"), ("C", "said")]);
    assert_eq!(read("B='x'", Style::Raw), [("B".into(), "'x'".into())]);
}

#[test]
fn a_front_follows_the_public_key_of_its_backend_and_refuses_a_secret_one() {
    let lab = Lab::new("borrowed");
    let set = |id: &str, value: &str| {
        let sealed = lab.sealed("shop", "ANON_KEY", value);
        assert!(lab
            .ask(id, &format!("set shop ANON_KEY {sealed}"))
            .starts_with("ok\n"));
    };
    // {"role":"anon"}, then {"role":"service_role"}
    let (known, secret) = (
        "h.eyJyb2xlIjoiYW5vbiJ9.s",
        "h.eyJyb2xlIjoic2VydmljZV9yb2xlIn0.s",
    );
    lab.host().run().unwrap();
    assert!(
        lab.read("base/status").contains("apart front\n"),
        "no key yet"
    );
    set("1-0", known);
    let given = format!("VITE_KEY={known}\nVITE_URL=https://base.test\n");
    assert_eq!(lab.read("shop/front-build.env"), given);
    let status = lab.read("base/status");
    assert!(status.contains("lent front VITE_KEY\n") && status.contains("lent front VITE_URL\n"));
    assert!(!status.contains(known) && !status.contains("apart front"));
    for (id, value) in [("2-0", secret), ("3-0", "sb_secret_abc")] {
        set(id, value);
        assert_eq!(lab.read("shop/front-build.env"), given, "what it had");
        assert!(lab.read("base/status").contains("apart front\n"));
    }
    set("4-0", "sb_publishable_abc");
    assert!(lab
        .read("shop/front-build.env")
        .starts_with("VITE_KEY=sb_publishable_abc\n"));
}

#[test]
fn a_variable_ends_is_told_and_is_good_again_once_replaced() {
    let lab = Lab::new("ends");
    fs::write(lab.0.join("shop/env"), "TOKEN=canary\nOTHER=1\n").unwrap();
    let noted = lab.ask("1-0", "until shop TOKEN 2027-01-20 90\n");
    assert!(noted.starts_with("ok\nnoted"), "{noted}");
    let status = lab.read("base/status");
    assert!(status.contains("\ndates=on\n"), "{status}");
    let told = "\nends shop TOKEN 2027-01-20 90 2027-01-02 good\n";
    assert!(status.contains(told), "{status}");
    assert_eq!(lab.read("shop/ends"), "TOKEN - 2027-01-20\n");
    assert!(!lab.read("calls").contains("restart"));
    assert!(!(lab.read("base/ends.json") + &status).contains("canary"));
    let mode = |path: &str| fs::metadata(lab.0.join(path)).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode("base/ends.json"), mode("shop/ends")), (0o600, 0o644));

    for (days, state) in [(10, "good"), (11, "ending"), (18, "ending"), (19, "ended")] {
        lab.pass_to(TODAY + days);
        let line = format!("ends shop TOKEN 2027-01-20 90 2027-01-02 {state}\n");
        let status = lab.read("base/status");
        assert!(status.contains(&line), "{days}: {status}");
    }

    let asked = format!("set shop TOKEN {}", lab.sealed("shop", "TOKEN", "fresh"));
    assert!(lab.ask("2-0", &asked).starts_with("ok"));
    let line = "ends shop TOKEN never 90 2027-01-02 good\n";
    assert!(lab.read("base/status").contains(line));
    assert_eq!(lab.read("shop/ends"), "");
    lab.pass_to(TODAY + 90);
    assert!(lab.read("base/status").contains("2027-01-02 due\n"));
    assert_eq!(lab.read("shop/ends"), "", "a reminder refuses nothing");

    assert!(lab
        .ask("3-0", "until shop TOKEN never never")
        .starts_with("ok"));
    assert!(!lab.read("base/status").contains("ends shop"));
}

#[test]
fn a_revoked_variable_stays_so_until_another_value_comes() {
    let lab = Lab::new("revoked");
    fs::write(lab.0.join("shop/env"), "TOKEN=1\nOTHER=1\n").unwrap();
    assert!(lab.ask("1-0", "revoke shop TOKEN").starts_with("ok"));
    assert_eq!(lab.read("shop/env"), "TOKEN=1\nOTHER=1\n");
    assert!(lab
        .ask("1-1", "until shop TOKEN never never")
        .starts_with("ok"));
    assert!(lab
        .ask("1-2", "until shop TOKEN 2028-01-01 never")
        .starts_with("ok"));
    assert_eq!(lab.read("shop/ends"), "TOKEN - revoked\n");
    assert!(!lab.read("calls").contains("restart"));
    let wrong = lab.sealed("shop", "OTHER", "x");
    assert!(lab
        .ask("1-3", &format!("set shop TOKEN {wrong}"))
        .starts_with("failed"));
    assert_eq!(lab.read("shop/ends"), "TOKEN - revoked\n");

    let values = lab.sealed("shop", "OTHER,TOKEN", "2\n2");
    let import = format!("import shop OTHER,TOKEN {values}");
    assert!(lab.ask("1-4", &import).starts_with("ok"));
    assert_eq!(lab.read("shop/ends"), "");

    assert!(lab.ask("1-5", "revoke shop TOKEN").starts_with("ok"));
    assert!(lab.ask("1-6", "unset shop TOKEN").starts_with("ok"));
    assert_eq!(lab.read("shop/ends"), "");
    assert!(lab.ask("1-7", "revoke shop OTHER").starts_with("ok"));
    fs::write(lab.0.join("shop/env"), "").unwrap();
    lab.pass_to(TODAY);
    assert_eq!(lab.read("shop/ends"), "", "a name removed by hand is gone");
}

#[test]
fn an_end_that_is_not_acceptable_changes_nothing() {
    let lab = Lab::new("no-end");
    fs::write(lab.0.join("shop/env"), "TOKEN=1\n").unwrap();
    fs::write(lab.0.join("shop/previews.env"), "TOKEN=1\n").unwrap();
    for (at, request) in [
        "until shop TOKEN 2027-01-01 never",
        "until shop TOKEN 2047-01-01 never",
        "until shop TOKEN 2027-02-30 never",
        "until shop TOKEN never 0",
        "until shop TOKEN never 3651",
        "until shop TOKEN",
        "until shop ABSENT 2027-02-01 never",
        "until nope TOKEN 2027-02-01 never",
        "until shop@previews TOKEN 2027-02-01 never",
        "revoke shop ABSENT",
        "revoke shop",
    ]
    .iter()
    .enumerate()
    {
        let answer = lab.ask(&format!("{at}-0"), request);
        assert!(answer.starts_with("failed\n"), "{request}: {answer}");
    }
    assert!(!lab.read("base/status").contains("ends "));
    assert!(lab
        .ask("20-0", "until shop TOKEN 2027-01-02 never")
        .starts_with("ok"));

    fs::write(lab.0.join("base/ends.json"), "nothing readable").unwrap();
    assert!(lab.host().run().is_err());
    assert_eq!(lab.read("shop/ends"), "TOKEN - 2027-01-02\n");
}

#[test]
fn an_end_follows_a_variable_to_those_who_are_given_it() {
    let lab = Lab::new("ends-given");
    fs::write(lab.0.join("company/env"), "MAIL=1\nZONE=1\n").unwrap();
    fs::write(lab.0.join("staging/env"), "ZONE=2\n").unwrap();
    fs::write(lab.0.join("wiki/env"), "OWN=1\n").unwrap();
    fs::write(lab.0.join("shop/env"), "ANON_KEY=1\n").unwrap();
    assert!(lab.ask("1-0", "revoke company MAIL").starts_with("ok"));
    assert!(lab.ask("1-1", "revoke company ZONE").starts_with("ok"));
    assert!(lab
        .ask("1-2", "until shop ANON_KEY 2027-02-01 never")
        .starts_with("ok"));
    // The one of the last group is given in place of the revoked one.
    assert_eq!(lab.read("wiki/ends"), "MAIL company revoked\n");
    assert_eq!(lab.read("shop/front-ends"), "VITE_KEY shop 2027-02-01\n");
    fs::write(lab.0.join("wiki/env"), "OWN=1\nMAIL=2\n").unwrap();
    lab.pass_to(TODAY);
    assert_eq!(lab.read("wiki/ends"), "");
}

#[test]
fn an_end_holds_for_the_vault_even_while_it_is_away() {
    let lab = Lab::new("ends-vault");
    fs::write(lab.0.join("vault-names"), "KEY\n").unwrap();
    assert!(lab.ask("1-0", "revoke till KEY").starts_with("ok"));
    assert_eq!(lab.read("shop/till-ends"), "KEY - revoked\n");
    let vault = fs::read(lab.0.join("vault")).unwrap();
    fs::write(lab.0.join("vault"), "#!/bin/sh\nexit 1\n").unwrap();
    lab.pass_to(TODAY);
    assert_eq!(lab.read("shop/till-ends"), "KEY - revoked\n");
    assert!(lab
        .read("base/status")
        .contains("ends till KEY never never 2027-01-02 revoked"));
    assert!(lab
        .ask("1-1", "until till KEY 2027-02-01 never")
        .starts_with("failed"));
    fs::write(lab.0.join("vault"), vault).unwrap();
    let asked = format!("set till KEY {}", lab.sealed("till", "KEY", "new"));
    assert!(lab.ask("1-2", &asked).starts_with("ok"));
    assert_eq!(lab.read("shop/till-ends"), "");
}
