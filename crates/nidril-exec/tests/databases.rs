use nidril_exec::{shown, Action, Executor};
use std::{fs, path::PathBuf, thread, time::Duration};

fn scram() -> String {
    format!(
        "SCRAM-SHA-256$4096:{}==${}=:{}=",
        "a".repeat(22),
        "b+/".repeat(14) + "b",
        "C".repeat(43)
    )
}

#[test]
fn a_database_is_lent_for_a_day_at_most_and_no_password_is_taken() {
    let native = format!("*{}", "0A".repeat(20));
    for text in [
        format!("lend shop read 1 {}", scram()),
        format!("lend my-shop write 24 {native}"),
        "recall shop".into(),
        "load shop old_2026.sql.gz".into(),
        "databases".into(),
    ] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in [
        "lend shop read 1".into(),
        "lend shop read 1 a-password".into(),
        format!("lend shop read 0 {native}"),
        format!("lend shop read 25 {native}"),
        format!("lend shop read 01 {native}"),
        format!("lend shop all 1 {native}"),
        format!("lend ../shop read 1 {native}"),
        format!("lend shop read 1 {}", native.to_lowercase()),
        format!("lend shop read 1 {native}'"),
        format!("lend shop read 1 {}", scram().replace("4096", "1")),
        format!("lend shop read 1 {}", scram().replace('+', "'")),
        format!("lend shop read 1 {native} more"),
        "recall".into(),
        "recall shop ledger".into(),
        "load shop".into(),
        "load shop ../secret".into(),
        "load shop /etc/shadow".into(),
        "load shop .lock".into(),
        "load shop -".into(),
        "load shop a;id".into(),
        format!("load shop {}", "a".repeat(101)),
    ] {
        assert!(text.parse::<Action>().is_err(), "{text:?}");
    }
}

#[test]
fn a_digest_is_not_shown() {
    let asked = format!("lend shop read 1 {}", scram());
    assert_eq!(shown(&asked), "lend shop read 1 …");
}

#[test]
fn what_is_asked_is_left_for_the_service_that_does_it() {
    let dir: PathBuf = std::env::temp_dir().join(format!("nidril-lend-{}", std::process::id()));
    for name in ["drafts", "inbox", "done"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    fs::write(dir.join("status"), "database shop postgresql\n").unwrap();
    let action = "recall shop".parse().unwrap();
    let off = Executor::new([]).unwrap();
    assert!(off.execute(&action).is_err());
    assert!(off.execute(&"databases".parse().unwrap()).is_err());

    let place = dir.clone();
    let service = thread::spawn(move || {
        let request = loop {
            if let Some(entry) = fs::read_dir(place.join("inbox")).unwrap().next() {
                break entry.unwrap();
            }
            thread::sleep(Duration::from_millis(10));
        };
        let asked = fs::read_to_string(request.path()).unwrap();
        fs::write(place.join(".answer"), "failed\nit is not open").unwrap();
        let answer = place.join("done").join(request.file_name());
        fs::rename(place.join(".answer"), answer).unwrap();
        asked
    });
    let host = Executor::new([]).unwrap().lending(dir.clone());
    let can = host.execute(&"capabilities".parse().unwrap()).unwrap();
    assert!(can.contains("changes=rollback,lend,load\n"), "{can}");
    assert!(can.contains("\ndatabases=on"), "{can}");
    assert_eq!(host.execute(&action).unwrap_err(), "it is not open");
    assert_eq!(service.join().unwrap(), "recall shop\n");
    let told = host.execute(&"databases".parse().unwrap()).unwrap();
    assert!(told.starts_with("database shop postgresql"), "{told}");
    fs::remove_dir_all(dir).unwrap();
}
