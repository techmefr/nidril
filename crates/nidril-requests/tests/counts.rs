use nidril_requests::Counts;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
};

const NOW: u64 = 1_800_000_000;

struct Lab(PathBuf);

impl Lab {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("nidril-requests-{name}-{}", std::process::id()));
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
        let kept = self.0.join("counts");
        let mut counts = Counts::load(&kept);
        counts.read(&self.0.join("journal"), names, now).unwrap();
        counts.save(&kept).unwrap();
        counts.report(now)
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn of<'a>(report: &'a str, start: &str) -> &'a str {
    report
        .lines()
        .find_map(|line| line.strip_prefix(start))
        .unwrap_or_else(|| panic!("no {start} in {report}"))
}

#[test]
fn what_was_asked_is_found_in_the_counts_once() {
    let lab = Lab::new("once");
    lab.write(&format!(
        "{NOW}.120 shop 200 0.010 1000\n{NOW}.130 shop 304 0.010 0\n{NOW}.140 shop 404 0.010 50\n{NOW}.150 shop 502 2.000 20\n{NOW}.150 wiki 200 0.000 7\n"
    ));
    let told = lab.report(&["shop", "wiki", "quiet"], NOW);
    assert!(of(&told, "day shop ").starts_with("4 1 1 1 1 1070 "));
    assert_eq!(of(&told, "day wiki "), "1 1 0 0 0 7 1");
    assert_eq!(of(&told, "day quiet "), "0 0 0 0 0 0 -");
    assert_eq!(of(&told, "recent shop "), "4 1");
    let hours = of(&told, "hours shop ");
    assert_eq!(hours.split(',').count(), 24);
    assert!(hours.ends_with(",0,4"));
    assert!(of(&told, "errors shop ").ends_with(",0,1"));
    assert_eq!(of(&told, "at="), NOW.to_string());

    assert_eq!(lab.report(&["shop", "wiki", "quiet"], NOW), told);
    lab.write(&format!("{NOW}.200 shop 200 0.010 1\n"));
    let told = lab.report(&["shop"], NOW);
    assert!(of(&told, "day shop ").starts_with("5 2 1 1 1 1071 "));
    assert!(!told.contains("wiki"));
}

#[test]
fn the_late_duration_is_that_of_95_answers_in_100() {
    let lab = Lab::new("late");
    lab.write(&format!("{NOW}.0 shop 200 0.100 1\n").repeat(95));
    lab.write(&format!("{NOW}.0 shop 200 9.000 1\n").repeat(5));
    // Open for an hour, and no answer is slow for it.
    lab.write(&format!("{NOW}.0 shop 101 3600.000 1\n").repeat(50));
    let late = |told: &str| -> u64 {
        let day = of(told, "day shop ").to_string();
        day.rsplit(' ').next().unwrap().parse().unwrap()
    };
    let told = lab.report(&["shop"], NOW);
    assert!((100..=110).contains(&late(&told)), "{told}");
    lab.write(&format!("{NOW}.0 shop 200 9.000 1\n"));
    let told = lab.report(&["shop"], NOW);
    assert!((9000..=9900).contains(&late(&told)), "{told}");
}

#[test]
fn nothing_is_lost_when_the_journal_is_changed_for_a_new_one() {
    let lab = Lab::new("changed");
    let line = format!("{NOW}.0 shop 200 0.010 1\n");
    lab.write(&line);
    lab.report(&["shop"], NOW);
    lab.write(&line);
    fs::rename(lab.0.join("journal"), lab.0.join("journal.1")).unwrap();
    assert!(of(&lab.report(&["shop"], NOW), "day shop ").starts_with("2 "));
    lab.write(&line);
    assert!(of(&lab.report(&["shop"], NOW), "day shop ").starts_with("3 "));
    assert!(of(&lab.report(&["shop"], NOW), "day shop ").starts_with("3 "));
    // Emptied in place, it is read from its start.
    fs::write(lab.0.join("journal"), "").unwrap();
    lab.report(&["shop"], NOW);
    lab.write(&line);
    assert!(of(&lab.report(&["shop"], NOW), "day shop ").starts_with("4 "));
}

#[test]
fn a_line_half_written_waits_and_a_wrong_one_is_left() {
    let lab = Lab::new("half");
    lab.write(&format!("odd\n{NOW}.0 shop 200 -1 1\n{NOW}.0 shop 200 inf 1\n{NOW}.0 other 200 0.1 1\n{NOW}.0 shop 20"));
    lab.write("");
    assert!(of(&lab.report(&["shop"], NOW), "day shop ").starts_with("0 "));
    lab.write("0 0.010 5\n");
    assert!(of(&lab.report(&["shop"], NOW), "day shop ").starts_with("1 1 0 0 0 5 "));
    lab.write(&format!("{} shop 200 0.1 1\n", "x".repeat(5000)));
    lab.write(&format!("{NOW}.0 shop 200 0.010 5\n"));
    assert!(of(&lab.report(&["shop"], NOW), "day shop ").starts_with("2 "));
    fs::write(lab.0.join("counts"), "{broken").unwrap();
    assert!(of(&lab.report(&["shop"], NOW), "day shop ").starts_with("2 "));
}

#[test]
fn errors_are_recent_for_ten_minutes_and_counted_for_a_day() {
    let lab = Lab::new("recent");
    lab.write(&format!("{NOW}.0 shop 503 0.010 1\n"));
    assert_eq!(of(&lab.report(&["shop"], NOW), "recent shop "), "1 1");
    let told = lab.report(&["shop"], NOW + 1200);
    assert_eq!(of(&told, "recent shop "), "0 0");
    assert!(of(&told, "day shop ").starts_with("1 "));
    assert_eq!(of(&told, "since="), NOW.to_string());
    let told = lab.report(&["shop"], NOW + 25 * 3600);
    assert!(of(&told, "day shop ").starts_with("0 "));
}
