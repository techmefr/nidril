use nidril_exec::{Action, Executor};
use std::{fs, path::PathBuf, thread, time::Duration};

#[test]
fn an_address_is_pointed_from_the_state_that_was_looked_at() {
    for text in [
        "dns",
        "point www.example.org 0123456789abcdef",
        "unpoint example.org",
    ] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in [
        "dns all",
        "point www.example.org",
        "point www.example.org 0123456789ABCDEF",
        "point www.example.org 0123456789abcde",
        "point www.example.org 0123456789abcdef 192.0.2.1",
        "point *.example.org 0123456789abcdef",
        "point WWW.example.org 0123456789abcdef",
        "point localhost 0123456789abcdef",
        "point example.org;id 0123456789abcdef",
        "point ../secret.org 0123456789abcdef",
        "unpoint",
        "unpoint www.example.org 0123456789abcdef",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text:?}");
    }
}

#[test]
fn a_host_without_a_zone_changes_none() {
    let host = Executor::new([]).unwrap();
    assert!(host.execute(&"dns".parse().unwrap()).is_err());
    assert!(host
        .execute(&"unpoint example.org".parse().unwrap())
        .is_err());
    let can = host.execute(&"capabilities".parse().unwrap()).unwrap();
    assert!(!can.contains("dns") && !can.contains("point"), "{can}");
}

#[test]
fn what_is_asked_is_left_for_the_service_that_holds_the_keys() {
    let dir: PathBuf = std::env::temp_dir().join(format!("nidril-dns-{}", std::process::id()));
    for name in ["drafts", "inbox", "done"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    fs::write(dir.join("status"), "zone example.org ovh read 1\n").unwrap();
    let place = dir.clone();
    let service = thread::spawn(move || {
        let request = loop {
            if let Some(entry) = fs::read_dir(place.join("inbox")).unwrap().next() {
                break entry.unwrap();
            }
            thread::sleep(Duration::from_millis(10));
        };
        let asked = fs::read_to_string(request.path()).unwrap();
        fs::write(place.join(".answer"), "failed\nthe zone changed").unwrap();
        let answer = place.join("done").join(request.file_name());
        fs::rename(place.join(".answer"), answer).unwrap();
        asked
    });
    let host = Executor::new([]).unwrap().pointing(dir.clone());
    let can = host.execute(&"capabilities".parse().unwrap()).unwrap();
    assert!(can.contains("changes=rollback,point\n"), "{can}");
    assert!(can.contains("\ndns=on"), "{can}");
    let action = "point www.example.org 0123456789abcdef".parse().unwrap();
    assert_eq!(host.execute(&action).unwrap_err(), "the zone changed");
    assert_eq!(
        service.join().unwrap(),
        "point www.example.org 0123456789abcdef\n"
    );
    let told = host.execute(&"dns".parse().unwrap()).unwrap();
    assert!(told.starts_with("zone example.org ovh read"), "{told}");
    fs::remove_dir_all(dir).unwrap();
}
