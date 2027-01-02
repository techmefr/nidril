use nidril_requests::speed::Speeds;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
};

const DAY: u64 = 86_400;
const NOW: u64 = 1_800_000_000;

struct Lab(PathBuf);

impl Lab {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("nidril-speed-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn write(&self, text: &str) {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.0.join("journal"))
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    fn report(&self, names: &[&str], now: u64) -> String {
        let kept = self.0.join("speeds");
        let mut speeds = Speeds::load(&kept);
        speeds.read(&self.0.join("journal"), names, now).unwrap();
        speeds.save(&kept).unwrap();
        speeds.report(now)
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn of(report: &str, start: &str) -> Vec<String> {
    let line = report.lines().find_map(|line| line.strip_prefix(start));
    line.unwrap_or_else(|| panic!("no {start} in {report}"))
        .split([' ', ','])
        .map(String::from)
        .collect()
}

fn near(text: &str, wanted: u64) -> bool {
    let value: u64 = text.parse().unwrap();
    (wanted..=wanted + wanted / 10 + 1).contains(&value)
}

#[test]
fn three_visits_in_four_go_at_least_this_fast() {
    let lab = Lab::new("usual");
    lab.write(&format!(
        "{NOW}.1 shop 1000 40 0\n{NOW}.2 shop 1200 - 0\n{NOW}.3 shop 2000 80 0\n{NOW}.4 shop 9000 600 250\n"
    ));
    for _ in 0..2 {
        let week = of(&lab.report(&["shop", "quiet"], NOW), "week shop ");
        assert_eq!((week[0].as_str(), week[3].as_str()), ("4", "0"));
        assert!(near(&week[1], 2000), "{week:?}");
        assert!(near(&week[2], 600), "{week:?}");
    }
    let quiet = lab.report(&["shop", "quiet"], NOW);
    assert_eq!(of(&quiet, "week quiet "), ["0", "-", "-", "-"]);
}

#[test]
fn what_is_not_a_measure_is_left_out() {
    let lab = Lab::new("wrong");
    lab.write(&format!(
        "{NOW} shop - - -\n{NOW} shop 10\n{NOW} other 10 10 10\n{NOW} shop a b c\nx shop 1 1 1\n{} shop 1 1 1\n{} shop 1 1 1\n{NOW} shop 500 - -",
        NOW + DAY,
        NOW - 8 * DAY
    ));
    let report = lab.report(&["shop"], NOW);
    assert_eq!(of(&report, "week shop "), ["0", "-", "-", "-"]);
    assert!(!report.contains("other"));
    lab.write("\n");
    assert_eq!(of(&lab.report(&["shop"], NOW), "week shop ")[0], "1");
}

#[test]
fn a_week_is_kept_day_by_day() {
    let lab = Lab::new("week");
    lab.write(&format!("{NOW} shop 1000 - -\n"));
    let days = of(&lab.report(&["shop"], NOW), "days shop ");
    assert_eq!(days.len(), 7);
    assert!(near(&days[6], 1000) && days[..6].iter().all(|day| day == "-"));
    let later = of(&lab.report(&["shop"], NOW + 6 * DAY), "days shop ");
    assert!(near(&later[0], 1000), "{later:?}");
    let gone = lab.report(&["shop"], NOW + 7 * DAY);
    assert_eq!(of(&gone, "week shop ")[0], "0");
}
