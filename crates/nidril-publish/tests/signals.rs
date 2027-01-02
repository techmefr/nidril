use nidril_publish::{Expected, Signals};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// The secret is `s3cret`.
const DIGEST: &str = "1ec1c26b50d5d3c58d9583181af8076655fe00756bf7285940ba3670f99fcba0";
const DAY: u64 = 86_400;

fn expected(seconds: u64) -> BTreeMap<String, Expected> {
    let text = format!(r#"{{"copy":{{"digest":"{DIGEST}","seconds":{seconds}}}}}"#);
    serde_json::from_str(&text).unwrap()
}

fn lab(name: &str) -> PathBuf {
    let directory =
        std::env::temp_dir().join(format!("nidril-signals-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn status(directory: &Path) -> String {
    fs::read_to_string(directory.join("status")).unwrap()
}

#[test]
fn a_task_is_heard_at_its_own_address_and_nowhere_else() {
    let lab = lab("heard");
    let signals = Signals::new("https://signals.test", expected(DAY), &lab, 1000).unwrap();
    let due = 1000 + DAY + DAY / 10;
    assert_eq!(
        status(&lab),
        format!("address=https://signals.test\nsignal copy {DAY} - ok {due}\n")
    );
    for wrong in [
        "/copy/other",
        "/copy",
        "/copy/",
        "/other/s3cret",
        "//s3cret",
        "/copy/s3cret/",
        "/copy/s3cret/done",
        "/copy/s3cret?x",
        &format!("/copy/{DIGEST}"),
    ] {
        assert!(!signals.hear(wrong, 2000).unwrap(), "{wrong}");
    }
    assert!(status(&lab).contains(" - ok "));

    assert!(signals.hear("/copy/s3cret", 5000).unwrap());
    let due = 5000 + DAY + DAY / 10;
    assert!(status(&lab).contains(&format!("signal copy {DAY} 5000 ok {due}\n")));
    assert!(signals.hear("/copy/s3cret/failed", 6000).unwrap());
    assert!(status(&lab).contains(" 6000 failed "));
    assert!(signals.hear("/copy/s3cret", 7000).unwrap());
    assert!(status(&lab).contains(" 7000 ok "));
    assert!(!status(&lab).contains("s3cret") && !status(&lab).contains(DIGEST));
    fs::remove_dir_all(lab).unwrap();
}

#[test]
fn what_was_heard_outlives_a_restart_and_a_new_pace_is_followed() {
    let lab = lab("restart");
    let signals = Signals::new("a", expected(3600), &lab, 1000).unwrap();
    assert!(signals.hear("/copy/s3cret/failed", 2000).unwrap());
    drop(signals);
    Signals::new("a", expected(3600), &lab, 2100).unwrap();
    assert!(status(&lab).contains("signal copy 3600 2000 failed 5960\n"));
    Signals::new("a", expected(DAY), &lab, 2100).unwrap();
    assert!(status(&lab).contains(&format!(" 2000 failed {}\n", 2000 + DAY + DAY / 10)));
    // Stopped for long: nobody could call, they get a little time.
    Signals::new("a", expected(3600), &lab, 50_000).unwrap();
    assert!(status(&lab).contains(" 2000 failed 50300\n"));
    // One that never called does not start anew at each restart.
    fs::remove_file(lab.join("status")).unwrap();
    Signals::new("a", expected(3600), &lab, 1000).unwrap();
    Signals::new("a", expected(3600), &lab, 3000).unwrap();
    assert!(
        status(&lab).contains("signal copy 3600 - ok 4960\n"),
        "{}",
        status(&lab)
    );
    // No longer waited for, it is no longer told.
    Signals::new("a", BTreeMap::new(), &lab, 3000).unwrap();
    assert_eq!(status(&lab), "address=a\n");
    fs::remove_dir_all(lab).unwrap();
}

#[test]
fn what_cannot_be_written_is_not_said_to_be_heard() {
    let lab = lab("full");
    let signals = Signals::new("a", expected(3600), &lab, 1000).unwrap();
    fs::remove_dir_all(&lab).unwrap();
    assert!(signals.hear("/copy/s3cret", 2000).is_err());
}
