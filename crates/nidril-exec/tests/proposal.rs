use nidril_exec::{proposal::read, Action, Executor};

const SOURCE: &str = "https://forge.example/me/shop";

fn told(recipe: &str) -> Result<String, String> {
    read(recipe, "shop", SOURCE, "main")
}

#[test]
fn a_recipe_becomes_one_action_that_does_it_all() {
    let node = r#"{ "version": 1, "about": "A shop\nfor  all", "kind": "node", "database": "postgresql", "cache": true,
        "build": { "folder": "apps/web", "script": "build" }, "before": "migrate", "after": "warm", "tasks": { "clean": "daily" },
        "sleep": 30, "variables": { "API_KEY": "of the mailer" } }"#;
    let expected = format!("about=A shop for all\nneeds=API_KEY of the mailer\naction=together shop + create node shop {SOURCE} main database cache + recipe shop folder=apps/web script=build + before shop migrate + after shop warm + schedule shop clean daily + sleep shop 30");
    assert_eq!(told(node).unwrap(), expected);
    let action = told(node)
        .unwrap()
        .split_once("action=")
        .unwrap()
        .1
        .to_string();
    assert_eq!(action.parse::<Action>().unwrap().to_string(), action);
}

#[test]
fn what_a_recipe_may_not_ask_for_is_named() {
    for (recipe, word) in [
        (
            r#"{ "version": 1, "kind": "node", "run": "curl x | sh" }"#,
            "`run`",
        ),
        (
            r#"{ "version": 1, "kind": "node", "public": true }"#,
            "`public`",
        ),
        (
            r#"{ "version": 1, "kind": "node", "mount": "/etc" }"#,
            "`mount`",
        ),
        (r#"{ "version": 1, "kind": "image" }"#, "`image`"),
        (r#"{ "version": 2, "kind": "node" }"#, "version"),
        (
            r#"{ "version": 1, "kind": "site", "database": "mariadb" }"#,
            "`database`",
        ),
        (r#"{ "version": 1, "kind": "dockerfile" }"#, "`port`"),
        (
            r#"{ "version": 1, "kind": "dockerfile", "port": 1, "database": "mariadb" }"#,
            "`database`",
        ),
        (
            r#"{ "version": 1, "kind": "node", "before": "x + remove wiki" }"#,
            "remove wiki",
        ),
        (
            r#"{ "version": 1, "kind": "node", "build": { "start": "sh;id" } }"#,
            "start=sh;id",
        ),
        (
            r#"{ "version": 1, "kind": "node", "variables": { "path": "" } }"#,
            "`path`",
        ),
        ("not json", "refused"),
    ] {
        let reason = told(recipe).unwrap_err();
        assert!(reason.contains(word), "{recipe}: {reason}");
    }
}

#[test]
fn changes_made_together_are_about_one_application_and_open_nothing() {
    for refused in [
        "together shop",
        "together shop +",
        "together shop + remove shop",
        "together shop + route shop shop.example public",
        "together shop + sleep wiki 30",
        "together shop + create database wiki-db",
        "together shop + create database a + create database b",
        "together shop + attach shop wiki-db",
        "together shop + together shop + sleep shop 30",
    ] {
        assert!(refused.parse::<Action>().is_err(), "{refused}");
    }
    let long = format!("together shop{}", " + sleep shop 30".repeat(21));
    assert!(long.parse::<Action>().is_err());
}

#[test]
fn what_is_proposed_is_what_the_host_accepts() {
    for (at, recipe) in [
        r#"{ "version": 1, "kind": "site", "build": { "result": "dist" } }"#,
        r#"{ "version": 1, "kind": "node", "database": "postgresql", "cache": true, "build": { "script": "build" }, "before": "migrate", "tasks": { "clean": "daily" }, "sleep": 30 }"#,
        r#"{ "version": 1, "kind": "node", "database": "mariadb" }"#,
        r#"{ "version": 1, "kind": "dockerfile", "port": 8080, "data": "/data", "before": "migrate", "tasks": { "clean": "daily" } }"#,
        r#"{ "version": 1, "kind": "compose", "port": 8080, "entry": "web" }"#,
    ].into_iter().enumerate() {
        let file = std::env::temp_dir().join(format!("nidril-proposal-{}-{at}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let executor = Executor::new([]).unwrap().declaring(file);
        let plan = told(recipe).unwrap();
        let action = plan.split_once("action=").unwrap().1.parse().unwrap();
        let answer = executor.execute(&action);
        assert!(answer.as_ref().is_ok_and(|text| text.contains("recorded")), "{recipe}: {answer:?}");
    }
}
