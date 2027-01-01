use nidril_exec::{Action, Executor};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const CRITICAL: &str = "CVE-2021-44906 critical 9.8 - minimist 1.2.0 1.2.6";
const UNFIXED: &str = "CVE-2020-0001 high 7.5 - lodash 4.0 -";

struct Host {
    dir: PathBuf,
    executor: Executor,
}

impl Host {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nidril-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for part in ["reports", "decisions"] {
            fs::create_dir_all(dir.join(part)).unwrap();
        }
        let executor = Executor::new([])
            .unwrap()
            .scanned(dir.join("reports"))
            .deciding(dir.join("decisions"));
        Self { dir, executor }
    }

    fn report(&self, name: &str, exposure: &str, lines: &[&str]) {
        let text = format!("exposure={exposure}\n{}\n", lines.join("\n"));
        fs::write(self.dir.join("reports").join(name), text).unwrap();
    }

    fn ask(&self, action: &str) -> Result<String, String> {
        self.executor.execute(&action.parse().unwrap())
    }

    fn states(&self) -> Vec<String> {
        let told = self.ask("decisions").unwrap();
        let state = |line: &str| line.rsplit(' ').next().unwrap().to_string();
        told.lines().map(state).collect()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn only_a_known_choice_and_a_known_reason_are_read() {
    for text in [
        "postpone shop CVE-2021-44906 30 planned",
        "postpone shop CVE-2021-44906 180 nofix",
        "accept shop GHSA-aaaa-bbbb-cccc protected",
        "reopen shop CVE-2021-44906",
        "decisions",
    ] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in [
        "postpone shop CVE-1 0 planned",
        "postpone shop CVE-1 181 planned",
        "postpone shop CVE-1 030 planned",
        "postpone shop CVE-1 +30 planned",
        "postpone shop CVE-1 planned",
        "accept shop CVE-1",
        "accept shop CVE-1 because",
        "accept shop ../CVE-1 planned",
        "accept shop exposure=none planned",
        "accept ../shop CVE-1 planned",
        "accept shop CVE-1 planned\naccept shop CVE-2 planned",
        "accept shop CVE-1 planned now",
        "reopen shop",
        "reopen shop all",
        "decisions shop",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text}");
    }
}

#[test]
fn a_decision_is_kept_for_one_application_and_taken_back() {
    let host = Host::new("kept");
    host.report("shop", "private", &[CRITICAL, UNFIXED]);
    host.report("wiki", "private", &[CRITICAL]);
    assert_eq!(host.ask("decisions").unwrap(), "");
    host.ask("postpone shop CVE-2021-44906 30 planned").unwrap();
    let told = host.ask("decisions").unwrap();
    let words: Vec<&str> = told.split(' ').collect();
    assert_eq!(
        words[..4],
        ["shop", "CVE-2021-44906", "postponed", "planned"]
    );
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let left = words[4].parse::<u64>().unwrap() - now;
    assert!((29 * 86_400..=30 * 86_400).contains(&left), "{left}");

    host.ask("accept shop CVE-2021-44906 protected").unwrap();
    let told = host.ask("decisions").unwrap();
    assert_eq!(told.lines().count(), 1);
    assert!(told.contains("accepted protected"), "{told}");

    host.ask("reopen shop CVE-2021-44906").unwrap();
    assert_eq!(host.ask("decisions").unwrap(), "");
    assert!(host.ask("reopen shop CVE-2021-44906").is_err());
}

#[test]
fn what_the_report_does_not_say_cannot_be_decided() {
    let host = Host::new("unsaid");
    host.report("shop", "private", &[CRITICAL]);
    assert!(host.ask("accept shop CVE-1999-0001 planned").is_err());
    assert!(host.ask("accept absent CVE-2021-44906 planned").is_err());
    let fixed = host.ask("accept shop CVE-2021-44906 nofix").unwrap_err();
    assert!(fixed.contains("fixed version"), "{fixed}");
    assert_eq!(host.ask("decisions").unwrap(), "");

    let closed = Executor::new([]).unwrap().scanned("/nowhere".into());
    for action in ["decisions", "accept shop CVE-2021-44906 planned"] {
        assert!(closed.execute(&action.parse().unwrap()).is_err());
    }
}

#[test]
fn a_decision_stops_when_what_it_rested_on_changes() {
    let host = Host::new("changes");
    host.report("shop", "private", &[CRITICAL, UNFIXED]);
    host.ask("accept shop CVE-2021-44906 protected").unwrap();
    host.ask("accept shop CVE-2020-0001 nofix").unwrap();
    assert_eq!(host.states(), ["held", "held"]);

    host.report("shop", "public", &[CRITICAL, UNFIXED]);
    assert_eq!(host.states(), ["exposed", "exposed"]);
    host.report("shop", "none", &[CRITICAL, UNFIXED]);
    assert_eq!(host.states(), ["held", "held"]);

    let fixed = UNFIXED.replace("4.0 -", "4.0 4.1");
    let exploited = CRITICAL.replace(" - ", " exploited ");
    host.report("shop", "private", &[&exploited, &fixed]);
    assert_eq!(host.states(), ["fixable", "exploited"]);

    host.report("shop", "private", &[]);
    assert_eq!(host.states(), ["gone", "gone"]);
    fs::remove_file(host.dir.join("reports/shop")).unwrap();
    assert_eq!(host.states(), ["unread", "unread"]);
}

#[test]
fn a_delay_that_is_over_is_told_and_what_was_repaired_leaves() {
    let host = Host::new("over");
    host.report("shop", "private", &[CRITICAL]);
    host.report("wiki", "private", &[CRITICAL]);
    let file = host.dir.join("decisions/status");
    let old = "old CVE-2021-44906 accepted planned 9 1 -\nshop CVE-2021-44906 postponed planned 9 1 -\nwiki CVE-2000-0001 accepted planned 9999999999 1 -\n";
    fs::write(&file, old).unwrap();
    assert_eq!(host.states(), ["unread", "ended", "gone"]);
    host.ask("accept wiki CVE-2021-44906 unused").unwrap();
    assert_eq!(host.states(), ["unread", "ended", "held"]);
}

#[test]
fn a_damaged_file_or_too_many_decisions_hide_nothing() {
    let host = Host::new("damaged");
    let many: Vec<String> = (1000..1100)
        .map(|n| format!("CVE-2021-{n} low 1 - a 1 2"))
        .collect();
    let lines: Vec<&str> = many.iter().map(String::as_str).collect();
    host.report("shop", "private", &lines);
    let accepted = (1000..1100)
        .take_while(|n| {
            host.ask(&format!("accept shop CVE-2021-{n} planned"))
                .is_ok()
        })
        .count();
    assert!((20..100).contains(&accepted), "{accepted}");
    assert_eq!(host.states().len(), accepted);

    let file = host.dir.join("decisions/status");
    fs::write(&file, "shop CVE-2021-1000 accepted\n").unwrap();
    assert!(host.ask("decisions").is_err());
    assert!(host.ask("accept shop CVE-2021-1000 planned").is_err());
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "shop CVE-2021-1000 accepted\n"
    );
}
