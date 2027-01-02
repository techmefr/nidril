use nidril_events::{receivers, signature, sources, Book, Config, Receiver, State, PAUSES};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const SECRET: &str = "whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw";

fn place(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nidril-events-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn to(name: &str, kinds: &[&str]) -> Receiver {
    Receiver {
        name: name.into(),
        url: format!("https://{name}.test/hook"),
        key: signature::key(SECRET),
        kinds: kinds.iter().map(|kind| (*kind).into()).collect(),
    }
}

fn config(dir: &Path) -> Config {
    Config {
        host: "web-1".into(),
        receivers: Vec::new(),
        publications: BTreeMap::from([("shop".into(), dir.join("board"))]),
        scripts: dir.join("runs"),
        alerts: dir.join("alerts"),
        channel: dir.join("channel"),
    }
}

/// The example published with the specification.
#[test]
fn the_signature_is_the_one_others_compute() {
    let key = signature::key(SECRET).unwrap();
    let signed = signature::sign(
        &key,
        "msg_p5jXN8AQM9LWM0D4loKWxJek",
        1_614_265_330,
        "{\"test\": 2432232314}",
    );
    assert_eq!(signed, "v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE=");
    for (bytes, text) in [
        (&b""[..], ""),
        (b"a", "YQ=="),
        (b"ab", "YWI="),
        (b"abc", "YWJj"),
    ] {
        assert_eq!(signature::encode(bytes), text);
        assert_eq!(signature::decode(text).unwrap(), bytes);
    }
    for secret in [
        "",
        "whsec_",
        "whsec_c2hvcnQ=",
        "MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw",
    ] {
        assert!(signature::key(secret).is_none(), "{secret}");
    }
}

#[test]
fn only_what_ends_from_now_on_is_told_once() {
    let dir = place("sources");
    let config = config(&dir);
    fs::write(
        &config.publications["shop"],
        "1 succeeded live abc 10 11 20\n",
    )
    .unwrap();
    fs::write(&config.alerts, "disk__ disk / is 95 % full\n").unwrap();
    let (mut book, all) = (
        Book::default(),
        [to("one", &[]), to("two", &["script.failed"])],
    );
    sources::look(&mut book, &config, &all, 100);
    fs::write(&config.alerts, "disk__ disk / is 96 % full\n").unwrap();
    sources::look(&mut book, &config, &all, 150);
    assert!(
        book.deliveries.is_empty(),
        "what was there before is not news"
    );

    fs::write(
        &config.publications["shop"],
        "3 running live ghi 40 41 -\n2 failed feat-a def 30 31 39\n1 succeeded live abc 10 11 20\n",
    )
    .unwrap();
    fs::write(
        &config.scripts,
        "run clean 50 4 failed schedule token=abc\nrun slow 50 4 stopped asked -\n",
    )
    .unwrap();
    fs::write(&config.alerts, "").unwrap();
    sources::look(&mut book, &config, &all, 200);
    sources::look(&mut book, &config, &all, 300);
    assert!(book.deliveries[3].body.contains("disk / is 96 % full"));
    let told: Vec<(&str, &str)> = book
        .deliveries
        .iter()
        .map(|one| (one.receiver.as_str(), one.kind.as_str()))
        .collect();
    assert_eq!(
        told,
        [
            ("one", "publication.failed"),
            ("one", "script.failed"),
            ("two", "script.failed"),
            ("one", "alert.over"),
        ]
    );
    let first: serde_json::Value = serde_json::from_str(&book.deliveries[0].body).unwrap();
    assert_eq!(first["subject"], "shop");
    assert_eq!(first["data"]["preview"], "feat-a");
    assert_eq!(first["data"]["seconds"], 8);
    assert!(book
        .deliveries
        .iter()
        .all(|one| !one.body.contains("token")));
    assert_eq!(book.deliveries[1].event, book.deliveries[2].event);
    assert_ne!(book.deliveries[1].id, book.deliveries[2].id);

    // Kept from one look to the next, and never replaced when it is damaged.
    let path = dir.join("book");
    book.save(&path).unwrap();
    assert_eq!(Book::load(&path).unwrap().deliveries.len(), 4);
    fs::write(&path, "{").unwrap();
    assert!(Book::load(&path).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_receiver_that_is_down_waits_alone_and_not_for_ever() {
    let dir = place("down");
    let config = config(&dir);
    let all = [to("down", &[]), to("up", &[])];
    let mut book = Book::default();
    sources::look(&mut book, &config, &all, 0);
    fs::write(&config.alerts, "a\nb\n").unwrap();
    sources::look(&mut book, &config, &all, 10);

    let mut asked = Vec::new();
    book.deliver(&all, 10, |receiver, _| {
        asked.push(receiver.name.clone());
        (receiver.name == "up").then_some(204)
    });
    asked.sort();
    assert_eq!(
        asked,
        ["down", "up", "up"],
        "one try for the one that is down"
    );
    book.deliver(&all, 11, |receiver, _| {
        assert_eq!(receiver.name, "down", "what was received is not sent again");
        Some(500)
    });

    let mut now = 11;
    for pause in PAUSES {
        now += pause;
        book.deliver(&all, now, |_, _| Some(503));
    }
    let failed = book
        .deliveries
        .iter()
        .find(|one| one.receiver == "down")
        .unwrap();
    assert_eq!((failed.state, failed.code), (State::Failed, Some(503)));
    let id = failed.id.clone();
    let report = book.report(&all, &["bad".into()], now);
    assert!(report.contains("receiver down silent"), "{report}");
    assert!(
        report.contains("receiver up good 0 10 signed -"),
        "{report}"
    );
    assert!(report.contains("receiver bad unusable"), "{report}");
    assert!(!report.contains("https://"), "{report}");

    for _ in 0..5 {
        book.resend(&id, now).unwrap();
        assert!(book.resend(&id, now).is_err(), "it is waiting");
        book.deliver(&all, now, |_, _| Some(200));
    }
    assert!(book.resend(&id, now).is_err(), "not more than a few times");
    assert!(book.resend("000000000000", now).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_address_from_the_console_is_signed_or_not_used() {
    let dir = place("channel");
    let config = config(&dir);
    for (given, known, wrong) in [
        ("".to_string(), 0, 0),
        ("URL=https://a.test/x\n".into(), 0, 1),
        (format!("URL=ftp://a.test/x\nSECRET={SECRET}\n"), 0, 1),
        (format!("URL=https://a.test/\"x\nSECRET={SECRET}\n"), 0, 1),
        (format!("URL=https://a.test/x\nSECRET={SECRET}\n"), 1, 0),
    ] {
        fs::write(&config.channel, &given).unwrap();
        let (kept, bad) = receivers(&config);
        assert_eq!((kept.len(), bad.len()), (known, wrong), "{given}");
    }
    let (kept, _) = receivers(&config);
    let mut book = Book::default();
    book.greet("web-1", &kept, 1);
    book.greet("web-1", &kept, 2);
    assert_eq!(book.deliveries.len(), 1, "greeted once");
    assert_eq!(book.deliveries[0].kind, "nidril.hello");
    fs::remove_dir_all(dir).unwrap();
}
