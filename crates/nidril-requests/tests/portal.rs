use nidril_requests::{
    portal::{page, publish, Tile, Tiles},
    standing::LANGUAGES,
};
use std::{env, fs};

const NOW: u64 = 1_000_000;

fn tile(address: &str, groups: &[&str], probe: Option<&str>, is_link: bool) -> Tile {
    Tile {
        address: address.into(),
        groups: groups.iter().map(|one| (*one).into()).collect(),
        probe: probe.map(Into::into),
        is_link,
        indicators: Vec::new(),
    }
}

fn tiles() -> Tiles {
    Tiles::from([
        (
            "shop".into(),
            tile("https://shop.test", &[], Some("shop"), false),
        ),
        (
            "desk".into(),
            tile("https://desk.test", &["editors", "writers"], None, false),
        ),
        (
            "wiki".into(),
            tile("https://wiki.test/a", &["editors"], Some("far"), true),
        ),
    ])
}

fn line<'a>(text: &'a str, name: &str) -> &'a str {
    let wanted = format!("data-tile=\"{name}\"");
    text.lines().find(|line| line.contains(&wanted)).unwrap()
}

#[test]
fn a_tile_of_a_group_is_wholly_inside_its_condition() {
    let text = page(&tiles(), "", "", NOW, &LANGUAGES[0]).unwrap();
    assert!(line(&text, "shop").starts_with("<li"));
    for (name, groups) in [("desk", "editors|writers"), ("wiki", "editors")] {
        let line = line(&text, name);
        let start =
            format!("<!--# if expr=\"$nidril_circles = /(?:^|,)(?:{groups})(?![^,])/\" --><li");
        assert!(line.starts_with(&start), "{line}");
        assert!(line.ends_with("</li><!--# endif -->"), "{line}");
        assert_eq!(text.matches(&format!("https://{name}.test")).count(), 1);
    }
}

#[test]
fn a_state_is_told_when_it_is_fresh_and_asked_for() {
    let said = format!("at={NOW}\nshop up 5 100 60\nfar down 5 0 60\n");
    let text = page(&tiles(), &said, "", NOW + 60, &LANGUAGES[0]).unwrap();
    assert!(line(&text, "shop").contains("state up"));
    assert!(line(&text, "wiki").contains("state down"));
    assert!(!line(&text, "desk").contains("class=\"state"));
    let late = page(&tiles(), &said, "", NOW + 600, &LANGUAGES[0]).unwrap();
    assert!(!late.contains("state up") && !late.contains("state down"));
}

#[test]
fn a_group_that_would_break_its_condition_is_refused() {
    for group in ["", "a$", "a/b", "a|b", "a\" -->", "A"] {
        let tiles = Tiles::from([(
            "one".into(),
            tile("https://one.test", &[group], None, false),
        )]);
        assert!(page(&tiles, "", "", NOW, &LANGUAGES[0]).is_err(), "{group}");
    }
}

#[test]
fn every_language_has_its_page() {
    let directory = env::temp_dir().join(format!("nidril-portal-{}", std::process::id()));
    publish(&tiles(), "", "", NOW, &directory).unwrap();
    let mut titles = std::collections::BTreeSet::new();
    for words in &LANGUAGES {
        let text = fs::read_to_string(directory.join(format!("{}.html", words.code))).unwrap();
        titles.insert(
            text.lines()
                .find(|line| line.starts_with("<title>"))
                .unwrap()
                .to_owned(),
        );
    }
    fs::remove_dir_all(&directory).unwrap();
    assert_eq!(titles.len(), LANGUAGES.len());
}

#[test]
fn a_tile_shows_what_its_application_tells_and_nothing_old() {
    let mut tiles = tiles();
    tiles.get_mut("desk").unwrap().indicators = vec!["books".into(), "to-sort".into()];
    let told = format!("at={NOW}\ndesk books 12 <b>\ndesk to-sort \nshop books 7\n");
    let text = page(&tiles, "", &told, NOW + 60, &LANGUAGES[0]).unwrap();
    let desk = line(&text, "desk");
    assert!(
        desk.contains("books <strong><bdi>12 &lt;b&gt;</bdi></strong>"),
        "{desk}"
    );
    assert!(
        desk.contains("to sort <strong><bdi>—</bdi></strong>"),
        "{desk}"
    );
    assert!(desk.starts_with("<!--# if") && desk.ends_with("<!--# endif -->"));
    assert!(!line(&text, "shop").contains("figures"));
    let late = page(&tiles, "", &told, NOW + 600, &LANGUAGES[0]).unwrap();
    assert!(!late.contains("12 &lt;"));
}
