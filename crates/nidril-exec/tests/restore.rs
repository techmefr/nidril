use nidril_exec::{Action, Executor};
use std::{fs, path::PathBuf, thread, time::Duration};

#[test]
fn a_copy_is_always_named() {
    for text in [
        "restore shop 1a2b3c4d",
        "restore shop undo",
        "restore shop keep",
    ] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in [
        "restore",
        "restore shop",
        "restore shop latest",
        "restore shop 1a2b",
        "restore shop 1A2B3C4D",
        "restore shop --target",
        "restore shop 1a2b3c4d;id",
        "restore shop 1a2b3c4d /etc",
        "restore ../shop 1a2b3c4d",
        "restore shop 1a2b3c4d\nrestore shop keep",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text:?}");
    }
}

#[test]
fn a_restore_is_left_for_the_service_that_makes_it() {
    let dir: PathBuf = std::env::temp_dir().join(format!("nidril-restore-{}", std::process::id()));
    for name in ["drafts", "inbox", "done"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    let action = "restore shop 1a2b3c4d".parse().unwrap();
    assert!(Executor::new([]).unwrap().execute(&action).is_err());

    let place = dir.clone();
    let service = thread::spawn(move || {
        let request = loop {
            if let Some(entry) = fs::read_dir(place.join("inbox")).unwrap().next() {
                break entry.unwrap();
            }
            thread::sleep(Duration::from_millis(10));
        };
        let asked = fs::read_to_string(request.path()).unwrap();
        fs::write(place.join(".answer"), "ok\nshop is being restored").unwrap();
        fs::rename(
            place.join(".answer"),
            place.join("done").join(request.file_name()),
        )
        .unwrap();
        asked
    });
    let host = Executor::new([]).unwrap().saved(dir.clone());
    let can = host.execute(&"capabilities".parse().unwrap()).unwrap();
    assert!(can.contains("changes=rollback,restore\n"), "{can}");
    assert_eq!(host.execute(&action).unwrap(), "shop is being restored");
    assert_eq!(service.join().unwrap(), "restore shop 1a2b3c4d\n");
    fs::remove_dir_all(dir).unwrap();
}
