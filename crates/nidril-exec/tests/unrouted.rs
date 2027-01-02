use nidril_exec::{Action, Executor};
use std::{env, fs, path::PathBuf, process};

const SOURCE: &str = "https://forge.example/me/app main";

fn lab(name: &str) -> (PathBuf, Executor) {
    let file = env::temp_dir().join(format!("nidril-unrouted-{}-{name}.json", process::id()));
    let _ = fs::remove_file(&file);
    let host = Executor::new([]).unwrap().declaring(file.clone());
    (file, host.publishing())
}

fn run(executor: &Executor, text: &str) -> Result<String, String> {
    executor.execute(&text.parse::<Action>().unwrap())
}

#[test]
fn an_application_answers_nobody_from_outside_until_it_takes_an_address() {
    let (file, host) = lab("way");
    run(&host, &format!("create node api {SOURCE}")).unwrap();
    run(&host, "route api api.example.org public").unwrap();
    let told = run(&host, "unroute api").unwrap();
    assert!(told.starts_with("unroute api: "), "{told}");
    assert_eq!(run(&host, "declared").unwrap(), "api node\nunrouted=api");
    let text = fs::read_to_string(&file).unwrap();
    assert!(!text.contains("api.example.org"), "{text}");
    assert!(run(&host, "unroute api").is_err());

    assert!(run(&host, "route api api.example.org public")
        .unwrap_err()
        .contains("has no address"));
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    run(&host, "route api api.example.org private").unwrap();
    run(&host, "route api api.example.org public").unwrap();
    assert_eq!(
        run(&host, "declared").unwrap(),
        "api node\nroute=api api.example.org public"
    );

    run(&host, "unroute api").unwrap();
    run(&host, "route api usual").unwrap();
    assert_eq!(run(&host, "declared").unwrap(), "api node");
    assert!(run(&host, "route api usual").is_err());
}

#[test]
fn it_is_created_without_one_in_one_go() {
    let (file, host) = lab("created");
    for (name, made) in [
        ("api", format!("create node api {SOURCE}")),
        ("box", format!("create dockerfile box {SOURCE} 3000")),
        (
            "wiki",
            "create image wiki docker.io/me/wiki:2 3000".to_string(),
        ),
    ] {
        let action = format!("together {name} + {made} + unroute {name}");
        assert_eq!(action.parse::<Action>().unwrap().to_string(), action);
        run(&host, &action).unwrap();
        let told = run(&host, "declared").unwrap();
        assert!(told.contains(&format!("unrouted={name}")), "{told}");
    }
    let before = fs::read_to_string(&file).unwrap();
    let site = format!("together blog + create site blog {SOURCE} + unroute blog");
    assert!(run(&host, &site).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), before);
    for odd in [
        "unroute",
        "unroute api now",
        "unroute Api",
        "route api",
        "together api + route api usual",
    ] {
        assert!(odd.parse::<Action>().is_err(), "{odd}");
    }
    for absent in ["unroute ghost", "route ghost usual"] {
        assert!(run(&host, absent).is_err(), "{absent}");
    }
}

#[test]
fn what_is_said_of_visitors_and_an_absent_address_exclude_each_other() {
    let (file, host) = lab("visitors");
    run(&host, &format!("create node api {SOURCE}")).unwrap();
    for (on, off) in [
        ("limit api 60", "limit api none"),
        ("maintain api on", "maintain api off"),
        ("previews api on", "previews api off"),
        ("sleep api 30", "sleep api off"),
        (
            "redirect api old.example.org",
            "unredirect api old.example.org",
        ),
        (
            "header api X-Frame-Options DENY",
            "unheader api X-Frame-Options",
        ),
        ("refuse api 203.0.113.9", "admit api 203.0.113.9"),
    ] {
        run(&host, on).unwrap();
        let refusal = run(&host, "unroute api").unwrap_err();
        assert!(refusal.starts_with("this goes only with an address: "));
        run(&host, off).unwrap();
        run(&host, "unroute api").unwrap();
        let before = fs::read_to_string(&file).unwrap();
        assert!(run(&host, on).is_err(), "{on}");
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        run(&host, "route api usual").unwrap();
    }
    run(&host, "unroute api").unwrap();
    run(&host, "schedule api queue always").unwrap();
    run(&host, "scrape api /metrics").unwrap();
}

#[test]
fn what_it_is_lent_to_still_reaches_it() {
    let (_, host) = lab("lent");
    for name in ["api", "shop"] {
        run(&host, &format!("create node {name} {SOURCE}")).unwrap();
    }
    run(&host, &format!("create site blog {SOURCE}")).unwrap();
    run(&host, "create image wiki docker.io/me/wiki:2 3000").unwrap();
    run(&host, "unroute api").unwrap();
    run(&host, "borrow shop api address=API_URL").unwrap();
    run(&host, "path blog /api api").unwrap();

    for blind in [
        "borrow blog api address=VITE_API_URL",
        "borrow wiki api address=API_URL",
        "borrow shop api address=NUXT_PUBLIC_API_URL",
    ] {
        assert!(run(&host, blind).unwrap_err().contains("only seen by"));
    }
    run(&host, "borrow wiki api NAME=API_NAME").unwrap();
    run(&host, "route api usual").unwrap();
    run(&host, "borrow blog api address=VITE_API_URL").unwrap();
    assert!(run(&host, "unroute api").is_err());

    run(&host, "route blog blog.example.org public").unwrap_err();
    run(&host, "unborrow blog api").unwrap();
    run(&host, "unroute api").unwrap();
    assert!(run(&host, "route blog blog.example.org public").is_err());
    run(&host, "path blog /api api public").unwrap();
    run(&host, "route blog blog.example.org public").unwrap();
}
