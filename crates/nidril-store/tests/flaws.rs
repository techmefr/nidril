use nidril_store::{Accepted, Flaw, Scan, Store};
use std::path::PathBuf;

struct Lab(PathBuf, Store);

impl Lab {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("nidril-flaws-{}-{name}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let store = Store::open(&path).unwrap();
        Self(path, store)
    }

    fn scan(&mut self, at: i64, is_whole: bool, ids: &[&str]) {
        let scan = Scan {
            at,
            exposure: "public".into(),
            is_whole,
            found: ids
                .iter()
                .map(|id| (id.to_string(), format!("{id} high 7.5 - a 1 2")))
                .collect(),
        };
        self.1.learn_scan("web-1", "shop", &scan).unwrap();
    }

    fn one(&self, id: &str) -> Flaw {
        self.1.flaw("web-1", "shop", id).unwrap().unwrap()
    }

    fn follow(&mut self, id: &str, state: &str, at: i64) {
        let next = Flaw {
            state: state.into(),
            person: Some("Ana".into()),
            changed_at: at,
            changed_by: Some("ana".into()),
            ..self.one(id)
        };
        assert!(self.1.follow_flaw(&next).unwrap());
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", self.0.display()));
        }
    }
}

#[test]
fn what_a_scan_no_longer_finds_is_fixed_and_is_new_when_it_comes_back() {
    let mut lab = Lab::new("back");
    lab.scan(100, true, &["CVE-1", "CVE-2"]);
    lab.follow("CVE-1", "progress", 110);
    lab.scan(200, true, &["CVE-2"]);
    let fixed = lab.one("CVE-1");
    assert_eq!(
        (fixed.state.as_str(), fixed.changed_at, fixed.changed_by),
        ("fixed", 200, None)
    );
    // The same report again, then one that arrives late, change nothing.
    lab.scan(200, true, &["CVE-2"]);
    lab.scan(100, true, &["CVE-1", "CVE-2"]);
    assert_eq!(lab.one("CVE-1").state, "fixed");

    lab.scan(300, true, &["CVE-1", "CVE-2"]);
    let back = lab.one("CVE-1");
    assert_eq!((back.state.as_str(), back.changed_at), ("new", 300));
    assert_eq!(back.person.as_deref(), Some("Ana"));
}

#[test]
fn a_report_that_was_cut_fixes_nothing_and_a_hand_is_checked_by_the_next_scan() {
    let mut lab = Lab::new("cut");
    lab.scan(100, true, &["CVE-1", "CVE-2"]);
    lab.scan(200, false, &["CVE-2"]);
    assert_eq!(lab.one("CVE-1").state, "new");

    lab.follow("CVE-2", "fixed", 250);
    lab.scan(200, false, &["CVE-2"]);
    assert_eq!(lab.one("CVE-2").state, "fixed");
    lab.scan(300, false, &["CVE-2"]);
    assert_eq!(lab.one("CVE-2").state, "new");
}

#[test]
fn what_the_host_holds_for_not_applicable_is_new_once_it_no_longer_does() {
    let mut lab = Lab::new("held");
    lab.scan(100, true, &["CVE-1", "CVE-2"]);
    lab.follow("CVE-1", "todo", 110);
    let held = [Accepted {
        application: "shop".into(),
        flaw: "CVE-1".into(),
        reason: "unused".into(),
        until: 900,
    }];
    lab.1.learn_accepted("web-1", &held, 120).unwrap();
    assert_eq!(lab.one("CVE-1").reason.as_deref(), Some("unused"));
    assert_eq!(lab.one("CVE-2").reason, None);
    lab.1.learn_accepted("web-2", &[], 130).unwrap();
    assert!(lab.one("CVE-1").reason.is_some());

    lab.1.learn_accepted("web-1", &[], 140).unwrap();
    let back = lab.one("CVE-1");
    assert_eq!((back.state.as_str(), back.reason), ("new", None));
}

#[test]
fn what_is_gone_or_long_fixed_is_forgotten() {
    let mut lab = Lab::new("gone");
    lab.scan(100, true, &["CVE-1"]);
    lab.scan(200, true, &[]);
    lab.scan(200 + 91 * 86_400, true, &["CVE-2"]);
    assert_eq!(lab.1.flaw("web-1", "shop", "CVE-1").unwrap(), None);
    lab.1.keep_flaws_of("web-1", &["shop".into()]).unwrap();
    assert_eq!(lab.1.flaws().unwrap().len(), 1);
    lab.1.keep_flaws_of("web-1", &["wiki".into()]).unwrap();
    assert!(lab.1.flaws().unwrap().is_empty());
}
