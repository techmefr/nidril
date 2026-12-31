use nidril_exec::{Action, Executor};
use std::{fs, path::PathBuf};

fn lab(name: &str) -> (PathBuf, Executor) {
    let dir = std::env::temp_dir().join(format!("nidril-declare-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("declared.json");
    let _ = fs::remove_file(&file);
    let executor = Executor::new([]).unwrap().declaring(file.clone());
    (file, executor)
}

fn run(executor: &Executor, text: &str) -> Result<String, String> {
    executor.execute(&text.parse::<Action>().unwrap())
}

#[test]
fn only_a_plain_declaration_is_an_action() {
    let good = [
        "create site blog https://github.com/me/blog.git main",
        "create node api https://forge.example/me/api main database cache",
        "create database shop",
        "remove blog",
        "declared",
    ];
    for text in good {
        let action: Action = text.parse().unwrap();
        assert_eq!(action.to_string(), text);
    }
    for text in [
        "create site Blog https://github.com/me/blog main",
        "create site blog http://github.com/me/blog main",
        "create site blog https://user@github.com/me/blog main",
        "create site blog https://github.com/me main",
        "create site blog https://github.com/me/blog;reboot main",
        "create site blog https://github.com/me/blog -main",
        "create site blog https://github.com/me/blog main database",
        "create node api https://github.com/me/api main root",
        "create database a-name-that-is-far-too-long",
        "create shell x https://github.com/me/blog main",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text}");
    }
}

#[test]
fn declarations_get_their_own_ports_and_names_are_not_reused() {
    let (file, executor) = lab("ports");
    run(
        &executor,
        "create site blog https://github.com/me/blog.git main",
    )
    .unwrap();
    run(
        &executor,
        "create node api https://github.com/me/api main database",
    )
    .unwrap();
    assert!(run(&executor, "create database api").is_err());
    let declared: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(declared["apps"]["blog"]["repository"], "me/blog");
    assert_eq!(declared["apps"]["blog"]["port"], 8600);
    assert_eq!(declared["apps"]["api"]["port"], 8602);
    assert_eq!(declared["apps"]["api"]["database"], true);

    assert_eq!(run(&executor, "declared").unwrap(), "api node\nblog site");
    run(&executor, "remove blog").unwrap();
    assert!(run(&executor, "remove blog").is_err());
    assert_eq!(run(&executor, "declared").unwrap(), "api node");
}

#[test]
fn a_host_that_did_not_ask_for_it_declares_nothing() {
    let executor = Executor::new([]).unwrap();
    assert!(run(&executor, "create database shop").is_err());
}

#[test]
fn a_host_says_whether_it_takes_declarations() {
    let (_, open) = lab("capabilities");
    let told = run(&open, "capabilities").unwrap();
    assert!(told.contains("changes=rollback,create,remove\n"));
    let closed = Executor::new([]).unwrap();
    let told = run(&closed, "capabilities").unwrap();
    assert!(told.contains("changes=rollback\n"));
}
