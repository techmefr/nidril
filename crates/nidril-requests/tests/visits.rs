use nidril_requests::visits::Visits;
use std::{fs, path::PathBuf};

const DAY: u64 = 86_400;
const NOW: u64 = 1_800_000_000;

struct Lab(PathBuf);

impl Lab {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("nidril-visits-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn read(&self, journal: &str, now: u64) -> Visits {
        fs::write(self.0.join("journal"), journal).unwrap();
        let kept = self.0.join("kept");
        let mut visits = Visits::load(&kept);
        visits
            .read(&self.0.join("journal"), &["shop"], now)
            .unwrap();
        visits.save(&kept).unwrap();
        visits
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn pages_and_where_visitors_came_from_are_counted_over_a_week() {
    let lab = Lab::new("week");
    let before = NOW - DAY;
    let past = NOW - 8 * DAY;
    let journal = format!(
        "{past}.1 shop /old -\n{before}.1 shop / search.test\n{NOW}.2 shop /blog/one search.test\n\
         {NOW}.3 shop /blog/one -\n{NOW}.3 shop - -\n{NOW}.3 other / -\n{NOW}.3 shop / a b\nbroken\n"
    );
    let visits = lab.read(&journal, NOW);
    let wanted = format!(
        "at={NOW}\nviews 3 0,0,0,0,0,1,2\npage 2 /blog/one\npage 1 /\nfrom 2 search.test\n"
    );
    assert_eq!(visits.report("shop", NOW), wanted);
    assert_eq!(lab.read(&journal, NOW).report("shop", NOW), wanted);
    let later = lab
        .read(&journal, NOW + 6 * DAY)
        .report("shop", NOW + 6 * DAY);
    assert!(later.contains("views 2 2,0,0,0,0,0,0\npage 2 /blog/one\nfrom 1 search.test\n"));
    assert!(visits.report("other", NOW).contains("views 0 "));
}

#[test]
fn a_flood_of_invented_pages_stays_small() {
    let lab = Lab::new("flood");
    let journal: String = (0..2000)
        .map(|n| format!("{NOW}.0 shop /{n} s{n}.test\n"))
        .collect();
    let told = lab.read(&journal, NOW).report("shop", NOW);
    assert!(told.contains("views 2000 "), "{told}");
    assert_eq!(told.lines().count(), 2 + 15 + 10);
    assert!(fs::metadata(lab.0.join("kept")).unwrap().len() < 30_000);
}
