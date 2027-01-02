use nidril_exec::{Action, Executor};
use std::{fs, path::PathBuf, thread, time::Duration};

#[test]
fn a_generation_is_kept_by_its_number_and_a_plain_name() {
    for text in [
        "generations",
        "generation keep 42 before-move",
        "generation release 42",
    ] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in [
        "generations all",
        "generation",
        "generation keep 42",
        "generation keep before-move",
        "generation keep 0 first",
        "generation keep 042 first",
        "generation keep +42 first",
        "generation keep -1 first",
        "generation keep 12345678901 first",
        "generation keep 42 ../../etc",
        "generation keep 42 Before",
        "generation keep 42 $(id)",
        "generation keep 42 before move",
        "generation keep 42 a-name-much-too-long-for-it",
        "generation release",
        "generation release before-move",
        "generation release 42 now",
        "generation delete 42",
        "generation switch 42",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text:?}");
    }
}

#[test]
fn a_host_that_does_not_tell_them_keeps_nothing_apart() {
    let host = Executor::new([]).unwrap();
    for text in ["generations", "generation keep 42 first"] {
        assert!(host.execute(&text.parse().unwrap()).is_err(), "{text}");
    }
    let can = host.execute(&"capabilities".parse().unwrap()).unwrap();
    assert!(!can.contains("generation"), "{can}");
}

#[test]
fn what_is_asked_is_left_for_the_service_that_may() {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("nidril-generations-{}", std::process::id()));
    for name in ["drafts", "inbox", "done"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    fs::write(dir.join("status"), "at=1\ngeneration 42 1 26.11 runs -\n").unwrap();
    let place = dir.clone();
    let service = thread::spawn(move || {
        let request = loop {
            if let Some(entry) = fs::read_dir(place.join("inbox")).unwrap().next() {
                break entry.unwrap();
            }
            thread::sleep(Duration::from_millis(10));
        };
        let asked = fs::read_to_string(request.path()).unwrap();
        fs::write(
            place.join(".answer"),
            "failed\nthere is no such generation\n",
        )
        .unwrap();
        let answer = place.join("done").join(request.file_name());
        fs::rename(place.join(".answer"), answer).unwrap();
        asked
    });
    let host = Executor::new([]).unwrap().with_generations(dir.clone());
    let can = host.execute(&"capabilities".parse().unwrap()).unwrap();
    assert!(can.contains("changes=rollback,generation\n"), "{can}");
    assert!(can.contains("\ngenerations=on"), "{can}");
    assert_eq!(
        host.execute(&"generation keep 9 first".parse().unwrap())
            .unwrap_err(),
        "there is no such generation"
    );
    assert_eq!(service.join().unwrap(), "generation keep 9 first\n");
    assert_eq!(
        host.execute(&"generations".parse().unwrap()).unwrap(),
        "at=1\ngeneration 42 1 26.11 runs -"
    );
    fs::remove_dir_all(dir).unwrap();
}
