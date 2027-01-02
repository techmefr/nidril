use nidril_exec::{Action, Executor};
use serde_json::{json, Value};
use std::{env, fs, path::PathBuf, process};

const SOURCE: &str = "https://forge.example/me/app";

fn lab(name: &str) -> (PathBuf, Executor) {
    let file = env::temp_dir().join(format!("nidril-clone-{}-{name}.json", process::id()));
    let _ = fs::remove_file(&file);
    let host = Executor::new([]).unwrap().declaring(file.clone());
    (file, host.publishing())
}

fn run(executor: &Executor, text: &str) -> Result<String, String> {
    executor.execute(&text.parse::<Action>().unwrap())
}

fn kept(file: &PathBuf) -> Value {
    serde_json::from_str::<Value>(&fs::read_to_string(file).unwrap()).unwrap()["apps"].clone()
}

fn of<'a>(told: &'a str, key: &str) -> Vec<&'a str> {
    told.lines()
        .filter_map(|line| line.strip_prefix(key))
        .collect()
}

fn follow(host: &Executor, told: &str) {
    for action in of(told, "action=") {
        run(host, action).unwrap();
    }
}

const SET: [&str; 20] = [
    "recipe shop folder=apps/web script=build",
    "before shop migrate",
    "after shop warm",
    "schedule shop clean daily",
    "schedule shop digest never",
    "suspend shop clean",
    "limit shop 120",
    "proxy shop 50 30",
    "refuse shop 203.0.113.9",
    "header shop X-Frame-Options DENY",
    "header shop Referrer-Policy no-referrer",
    "forward shop /docs/* /guide/* permanent",
    "forward shop /sale /winter temporary",
    "cache shop /assets/* 86400",
    "stages shop 10,100 60",
    "pages shop 60",
    "copies shop 600 / /blog",
    "images shop 640,1200 75 images.example.com",
    "scrape shop /metrics",
    "rule shop orders rate orders_total 60m below 1",
];

#[test]
fn a_clone_is_set_like_the_first_with_ports_of_its_own() {
    let (file, host) = lab("same");
    run(
        &host,
        &format!("create node shop {SOURCE} main database cache"),
    )
    .unwrap();
    for one in SET {
        run(&host, one).unwrap();
    }
    let before = fs::read_to_string(&file).unwrap();
    let told = run(&host, "clone shop shop-test").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), before);
    assert_eq!(of(&told, "without="), ["data"]);
    assert!(of(&told, "action=").len() > 1, "{told}");
    follow(&host, &told);

    let apps = kept(&file);
    let (mut shop, mut copy) = (apps["shop"].clone(), apps["shop-test"].clone());
    let mut ports = Vec::new();
    for app in [&mut shop, &mut copy] {
        ports.push(app["port"].take());
        for part in ["stages", "pages", "copies", "images"] {
            ports.push(app[part]["port"].take());
        }
    }
    assert_eq!(shop, copy);
    let mut once: Vec<u64> = ports.iter().map(|port| port.as_u64().unwrap()).collect();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), 10);
    follow(&lab("elsewhere").1, &told);
    assert!(run(&host, of(&told, "action=")[0]).is_err());
}

#[test]
fn what_opens_or_belongs_to_the_first_stays_behind() {
    let (file, host) = lab("apart");
    run(&host, "create database ledger mariadb").unwrap();
    run(&host, "create group company").unwrap();
    run(
        &host,
        "create image wiki docker.io/me/wiki:2 3000 /data memory=1024",
    )
    .unwrap();
    run(&host, &format!("create node shop {SOURCE} main")).unwrap();
    let digest = "a".repeat(64);
    for one in [
        "attach shop ledger",
        "share company shop",
        "borrow shop wiki NAME=WIKI_NAME",
        "route shop shop.example.org public",
        "redirect shop old.example.org",
        &format!("hook shop cms {digest}"),
        "label shop front",
        "protect shop",
    ] {
        run(&host, one).unwrap();
    }
    let told = run(&host, "clone shop trial").unwrap();
    assert_eq!(
        of(&told, "without="),
        ["address", "hooks", "groups", "lent", "rest", "data"]
    );
    for word in ["ledger", "company", "wiki", "example.org", "front", &digest] {
        assert!(!told.contains(word), "{word}: {told}");
    }
    follow(&host, &told);
    let apps = kept(&file);
    assert_eq!(apps["trial"]["attached"], "trial-db");
    assert_eq!(
        apps["trial-db"],
        json!({ "kind": "database", "tool": "mariadb" })
    );
    for key in [
        "domain",
        "public",
        "groups",
        "hooks",
        "borrowed",
        "protected",
    ] {
        assert!(apps["trial"][key].is_null(), "{key}");
    }

    let told = run(&host, "clone wiki wiki-2").unwrap();
    assert_eq!(
        told,
        "without=data\naction=together wiki-2 + create image wiki-2 docker.io/me/wiki:2 3000 /data memory=1024"
    );
}

#[test]
fn a_clone_is_no_more_open_than_the_first() {
    let (file, host) = lab("closed");
    let host = host.joined("unused".into());
    run(&host, &format!("create dockerfile api {SOURCE} main 3000")).unwrap();
    run(&host, "join api for editors,writers").unwrap();
    let told = run(&host, "clone api api-2").unwrap();
    assert!(
        told.ends_with(" + join api-2 for editors,writers"),
        "{told}"
    );
    follow(&host, &told);
    assert_eq!(kept(&file)["api-2"]["signin"], true);

    // Where there is no sign-in, nothing is made rather than something open.
    let (other, bare) = lab("bare");
    assert!(run(&bare, of(&told, "action=")[0]).is_err());
    assert!(!other.exists());

    run(&host, "leave api").unwrap();
    run(&host, "unroute api").unwrap();
    let told = run(&host, "clone api api-3").unwrap();
    assert!(told.ends_with(" + unroute api-3"), "{told}");
}

#[test]
fn only_an_application_is_cloned_under_a_plain_name() {
    let (_, host) = lab("plain");
    run(&host, "create database ledger").unwrap();
    assert!(run(&host, "clone ledger other").is_err());
    assert!(run(&host, "clone absent other").is_err());
    run(&host, &format!("create node shop {SOURCE} main")).unwrap();
    run(&host, "header shop X-Words one + limit other 5").unwrap();
    assert!(run(&host, "clone shop other").is_err());
    for odd in [
        "clone shop",
        "clone shop Shop",
        "clone shop a b",
        "clone shop ../a",
        "clone shop this-name-is-much-too-long",
    ] {
        assert!(odd.parse::<Action>().is_err(), "{odd}");
    }
    for open in [
        "together shop + leave shop",
        "together shop + vouch shop off",
        "together shop + admit shop 203.0.113.9",
        "together shop + share company shop",
        "together shop + hook shop cms aaaa",
    ] {
        assert!(open.parse::<Action>().is_err(), "{open}");
    }
}
