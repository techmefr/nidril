use nidril_exec::{Action, Executor};
use std::{fs, path::PathBuf};

#[test]
fn a_component_is_found_in_every_application_that_holds_it() {
    for text in ["uses openssl", "uses @scope/name", "uses libstdc++"] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in ["uses", "uses a", "uses two words", "uses x;id", "uses *"] {
        assert!(text.parse::<Action>().is_err(), "{text:?}");
    }

    let dir: PathBuf =
        std::env::temp_dir().join(format!("nidril-components-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("shop"), "Lodash 4.17.15 npm\nexpress 5.0.0 npm\n").unwrap();
    fs::write(
        dir.join("wiki"),
        "lodash.merge 4.6.2 npm\nopenssl 3.5.9 deb\n",
    )
    .unwrap();
    let many: String = (0..500)
        .map(|n| format!("libmany{n} 1.{n} deb\n"))
        .collect();
    fs::write(dir.join("host"), many).unwrap();

    let host = Executor::new([]).unwrap().with_components(dir.clone());
    let uses = |text: &str| {
        host.execute(&format!("uses {text}").parse().unwrap())
            .unwrap()
    };
    assert_eq!(
        uses("lodash"),
        "total=2\nshop Lodash 4.17.15 npm\nwiki lodash.merge 4.6.2 npm"
    );
    assert_eq!(uses("absent"), "total=0");
    // A version or an origin is not a name.
    assert_eq!(uses("npm"), "total=0");
    let many = uses("libmany");
    assert!(many.starts_with("total=500\nhost libmany0 1.0 deb"));
    assert_eq!(many.lines().count(), 61);
    let can = host.execute(&"capabilities".parse().unwrap()).unwrap();
    assert!(can.contains("\ncomponents=on"), "{can}");
    fs::remove_dir_all(dir).unwrap();

    let without = Executor::new([]).unwrap();
    assert!(without.execute(&"uses openssl".parse().unwrap()).is_err());
}
