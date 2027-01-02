use nidril_exec::procfile::read;

const PACKAGE: &str = r#"{ "scripts": { "start": "node server.js", "serve:web": "node web.js", "queue": "node  queue.js --all", "migrate": "knex migrate", "clean": "node clean.js" } }"#;

fn told(processes: &str) -> Result<String, String> {
    let text = format!("{processes}\0{PACKAGE}");
    read(&text, "shop", "https://forge.example/me/shop", "main")
}

#[test]
fn each_type_becomes_what_it_is_here() {
    let all = "# ours\nweb: npm run serve:web\nworker: node queue.js --all\nrelease: yarn migrate\n\ncron: */15 * * * * npm run clean\n";
    let expected = "about=Procfile\naction=together shop + create node shop https://forge.example/me/shop main + recipe shop start=serve:web + before shop migrate + schedule shop clean 15min + schedule shop queue always";
    assert_eq!(told(all).unwrap(), expected);
    let usual = told("web: node server.js").unwrap();
    assert!(!usual.contains("recipe shop"), "{usual}");
}

#[test]
fn what_is_left_aside_is_told_by_its_line_and_never_done() {
    for (line, why) in [
        ("clock: npm run clean", "type"),
        ("worker: bundle exec sidekiq", "script"),
        ("worker: npm run absent", "script"),
        ("worker: npm run serve:web", "script"),
        ("worker: node queue.js --all; reboot", "script"),
        ("release: rm -rf /", "script"),
        ("cron: 61 * * * * npm run clean", "pace"),
        ("cron: daily npm run clean", "pace"),
        ("cron: 0 0 * * *", "pace"),
        ("web: npm start", "twice"),
        ("no process", "line"),
    ] {
        let told = told(&format!("web: npm start\n{line}")).unwrap();
        assert!(
            told.contains(&format!("\nleft=2 {why}\n")),
            "{line}: {told}"
        );
        assert!(
            told.ends_with("create node shop https://forge.example/me/shop main"),
            "{told}"
        );
    }
    let twice =
        told("web: npm start\nworker: npm run queue\ncron: 0 * * * * npm run queue").unwrap();
    assert!(
        twice.contains("left=3 twice") && twice.ends_with("schedule shop queue always"),
        "{twice}"
    );
}

#[test]
fn one_that_answers_nothing_or_stands_alone_is_refused() {
    assert!(told("worker: npm run queue")
        .unwrap_err()
        .contains("no web"));
    assert!(read(
        "web: npm start",
        "shop",
        "https://forge.example/me/shop",
        "main"
    )
    .is_err());
    assert!(read(
        "web: npm start\0[",
        "shop",
        "https://forge.example/me/shop",
        "main"
    )
    .is_err());
}
