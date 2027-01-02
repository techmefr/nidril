use nidril_exec::{Action, Executor};
use std::{fs, path::PathBuf, thread, time::Duration};

const MARK: &str = "0123456789abcdfghijklmnpqrsvwxyz";

#[test]
fn only_what_was_looked_at_is_applied() {
    for text in [
        "system",
        "upgrade prepare",
        "upgrade back",
        "upgrade restart",
        &format!("upgrade apply {MARK}"),
    ] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in [
        "system all",
        "upgrade",
        "upgrade now",
        "upgrade apply",
        "upgrade apply latest",
        "upgrade apply ../../../../etc/passwd/aaaaaaaaa",
        &format!("upgrade apply {MARK}0"),
        &format!("upgrade apply {MARK} force"),
        "upgrade prepare github:someone/else",
        "upgrade restart now",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text:?}");
    }
}

#[test]
fn a_host_that_does_not_allow_it_keeps_its_packages() {
    let host = Executor::new([]).unwrap();
    for text in ["system", "upgrade prepare", "upgrade restart"] {
        assert!(host.execute(&text.parse().unwrap()).is_err(), "{text}");
    }
    let can = host.execute(&"capabilities".parse().unwrap()).unwrap();
    assert!(!can.contains("system") && !can.contains("upgrade"), "{can}");
}

#[test]
fn what_is_asked_is_left_for_the_service_that_may() {
    let dir: PathBuf = std::env::temp_dir().join(format!("nidril-upgrade-{}", std::process::id()));
    for name in ["drafts", "inbox", "done"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    fs::write(dir.join("status"), "at=1\nversion=26.11\n").unwrap();
    let place = dir.clone();
    let service = thread::spawn(move || {
        let request = loop {
            if let Some(entry) = fs::read_dir(place.join("inbox")).unwrap().next() {
                break entry.unwrap();
            }
            thread::sleep(Duration::from_millis(10));
        };
        let asked = fs::read_to_string(request.path()).unwrap();
        fs::write(place.join(".answer"), "failed\nanother one is under way").unwrap();
        let answer = place.join("done").join(request.file_name());
        fs::rename(place.join(".answer"), answer).unwrap();
        asked
    });
    let host = Executor::new([]).unwrap().upgrading(dir.clone());
    let can = host.execute(&"capabilities".parse().unwrap()).unwrap();
    assert!(can.contains("changes=rollback,upgrade\n"), "{can}");
    assert!(can.contains("\nsystem=on"), "{can}");
    let action = format!("upgrade apply {MARK}").parse().unwrap();
    assert_eq!(
        host.execute(&action).unwrap_err(),
        "another one is under way"
    );
    assert_eq!(service.join().unwrap(), format!("upgrade apply {MARK}\n"));
    assert_eq!(
        host.execute(&"system".parse().unwrap()).unwrap(),
        "at=1\nversion=26.11"
    );
    fs::remove_dir_all(dir).unwrap();
}
