use nidril_core::intake::{admit, Entry, Kind, Refused};

fn entry(path: &str, kind: Kind) -> Entry {
    Entry {
        path: path.into(),
        kind,
    }
}

#[test]
fn traversal_dangerous_links_and_mutated_images_are_rejected() {
    let check = |entries| admit(entries, 10, 100, "sha256:a", "sha256:a");
    for path in ["../etc/passwd", "/etc/passwd", "a/../../b", "a\\..\\b"] {
        assert_eq!(
            check(vec![entry(path, Kind::File)]),
            Err(Refused::Traversal(path.into()))
        );
    }
    for target in ["/etc/passwd", "../../secret"] {
        assert_eq!(
            check(vec![entry("site/link", Kind::Link(target.into()))]),
            Err(Refused::Link("site/link".into()))
        );
    }
    let stored = check(vec![
        entry("site/index.html", Kind::File),
        entry("site/home", Kind::Link("index.html".into())),
    ])
    .unwrap();
    assert_eq!((stored.entries().len(), stored.digest()), (2, "sha256:a"));
    assert_eq!(
        admit(Vec::new(), 10, 100, "sha256:a", "sha256:b"),
        Err(Refused::Mutated)
    );
    assert_eq!(
        admit(Vec::new(), 101, 100, "sha256:a", "sha256:a"),
        Err(Refused::TooLarge)
    );
}
