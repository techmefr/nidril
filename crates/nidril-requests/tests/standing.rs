use nidril_requests::standing::{publish, Page, Pages, Standing, LANGUAGES};

const DAY: u64 = 86_400;
/// The first minute of 2028-02-29.
const LEAP: u64 = 1_835_395_200;

fn pages() -> Pages {
    let page = Page {
        applications: vec!["shop".into(), "wiki".into()],
        maintained: vec![],
    };
    [("open".to_string(), page)].into()
}

fn said(at: u64, shop: &str) -> String {
    format!("tool=gatus\nat={at}\nshop {shop} 12 100 60\nwiki up 9 100 60\nhidden down 1 0 60\n")
}

fn shown(standing: &Standing, said: &str, now: u64) -> String {
    standing.page(&pages()["open"], said, now, &LANGUAGES[0])
}

#[test]
fn a_page_tells_its_applications_and_no_other() {
    let mut standing = Standing::default();
    let text = said(LEAP, "up");
    standing.read(&text, &pages(), LEAP);
    let page = shown(&standing, &text, LEAP);
    assert!(page.contains("Everything answers") && page.contains("<bdi>shop</bdi>"));
    assert!(page.contains("No outage in 30 days") && page.contains("2028-02-29 · 100 %"));
    assert!(!page.contains("hidden") && !page.contains("gatus") && !page.contains("http://"));
    assert_eq!(page.matches("<li class=").count(), 60);
}

#[test]
fn an_outage_takes_two_silences_and_ends_with_an_answer() {
    let mut standing = Standing::default();
    let mut at = LEAP;
    let mut step = |standing: &mut Standing, word: &str| {
        at += 60;
        let text = said(at, word);
        standing.read(&text, &pages(), at);
        // Read again before the probes speak again, it counts once.
        standing.read(&text, &pages(), at + 30);
        shown(standing, &text, at)
    };
    step(&mut standing, "up");
    assert!(step(&mut standing, "down").contains("Everything answers"));
    assert!(step(&mut standing, "up").contains("No outage in 30 days"));
    step(&mut standing, "down");
    let page = step(&mut standing, "down");
    assert!(page.contains("Some services do not answer") && page.contains("Does not answer"));
    assert!(
        page.contains("2028-02-29 00:04 UTC</time> → under way"),
        "{page}"
    );
    let page = step(&mut standing, "up");
    assert!(page.contains("00:04 UTC</time> → <time datetime=\"2028-02-29T00:06Z\">"));
    assert!(page.contains("Everything answers") && page.contains("2028-02-29 · 50 %"));
}

#[test]
fn a_silence_is_never_rounded_away() {
    let mut standing = Standing::default();
    for minute in 0..1440 {
        let at = LEAP + minute * 60;
        let word = if minute == 700 { "down" } else { "up" };
        standing.read(&said(at, word), &pages(), at);
    }
    let now = LEAP + DAY - 60;
    assert!(shown(&standing, &said(now, "up"), now).contains("2028-02-29 · 99.9 %"));
}

#[test]
fn what_is_not_known_is_told_as_such() {
    let mut standing = Standing::default();
    let text = said(LEAP, "up");
    standing.read(&text, &pages(), LEAP);
    let later = shown(&standing, &text, LEAP + 600);
    assert!(later.contains("is not known") && !later.contains("Everything answers"));
    // Old words are not counted, nor words from ahead.
    let mut late = Standing::default();
    late.read(&text, &pages(), LEAP + 600);
    late.read(&said(LEAP + 900, "up"), &pages(), LEAP + 600);
    assert!(!shown(&late, &text, LEAP).contains("100 %"));
    assert!(shown(&late, "", LEAP).contains("is not known"));
}

#[test]
fn maintenance_is_not_an_outage() {
    let mut kept = pages();
    kept.get_mut("open").unwrap().maintained = vec!["shop".into()];
    let mut standing = Standing::default();
    for at in [LEAP, LEAP + 60, LEAP + 120] {
        standing.read(&said(at, "down"), &kept, at);
    }
    let page = standing.page(
        &kept["open"],
        &said(LEAP + 120, "down"),
        LEAP + 120,
        &LANGUAGES[0],
    );
    assert!(page.contains("Maintenance under way") && page.contains("No outage in 30 days"));
}

#[test]
fn a_month_is_kept_and_an_application_taken_off_is_forgotten() {
    let mut standing = Standing::default();
    for at in [LEAP, LEAP + 60] {
        standing.read(&said(at, "down"), &pages(), at);
    }
    standing.read(&said(LEAP + 120, "up"), &pages(), LEAP + 120);
    let now = LEAP + 30 * DAY;
    standing.read(&said(now, "up"), &pages(), now);
    let page = shown(&standing, &said(now, "up"), now);
    assert!(page.contains("No outage in 30 days") && page.contains("2028-03-30 · 100 %"));
    let mut fewer = pages();
    fewer.get_mut("open").unwrap().applications = vec!["wiki".into()];
    standing.read(&said(now + 60, "up"), &fewer, now + 60);
    assert!(!serde_json::to_string(&standing).unwrap().contains("shop"));
}

#[test]
fn pages_are_written_in_each_language_and_taken_away() {
    let directory = std::env::temp_dir().join(format!("nidril-standing-{}", std::process::id()));
    std::fs::create_dir_all(directory.join("former")).unwrap();
    publish(&Standing::default(), &pages(), "", LEAP, &directory).unwrap();
    assert!(!directory.join("former").exists());
    for words in &LANGUAGES {
        let page =
            std::fs::read_to_string(directory.join("open").join(format!("{}.html", words.code)));
        assert!(page
            .unwrap()
            .contains(&format!("<html lang=\"{}\"", words.code)));
    }
    std::fs::remove_dir_all(directory).unwrap();
}
