use nidril_exec::{Action, Executor};
use std::{fs, path::PathBuf, thread, time::Duration};

#[test]
fn only_an_address_can_be_unblocked() {
    for text in ["unblock 203.0.113.9", "unblock 2001:db8::1", "blocked"] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in [
        "unblock",
        "unblock all",
        "unblock --all",
        "unblock 203.0.113.0/24",
        "unblock 203.0.113.9 203.0.113.10",
        "unblock 203.0.113.9\nunblock 203.0.113.10",
        "unblock $(id)",
        "blocked now",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text}");
    }
}

#[test]
fn the_request_is_left_for_the_service_and_its_answer_is_told() {
    let dir: PathBuf = std::env::temp_dir().join(format!("nidril-guard-{}", std::process::id()));
    for name in ["drafts", "inbox", "done"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    let place = dir.clone();
    let service = thread::spawn(move || {
        for answer in ["ok\n203.0.113.9 may come back", "failed\nnot blocked"] {
            let request = loop {
                if let Some(entry) = fs::read_dir(place.join("inbox")).unwrap().next() {
                    break entry.unwrap();
                }
                thread::sleep(Duration::from_millis(10));
            };
            assert_eq!(
                fs::read_to_string(request.path()).unwrap(),
                "unblock 203.0.113.9\n"
            );
            fs::remove_file(request.path()).unwrap();
            let draft = place.join("done").join(".answer");
            fs::write(&draft, answer).unwrap();
            fs::rename(draft, place.join("done").join(request.file_name())).unwrap();
        }
    });
    let host = Executor::new([]).unwrap().guarding(dir.clone());
    let action = "unblock 203.0.113.9".parse().unwrap();
    assert_eq!(host.execute(&action).unwrap(), "203.0.113.9 may come back");
    assert_eq!(host.execute(&action).unwrap_err(), "not blocked");
    service.join().unwrap();
    fs::remove_dir_all(dir).unwrap();
}
