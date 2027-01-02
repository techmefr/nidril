use nidril_exec::{recognise::read, Action};

const SOURCE: &str = "https://forge.example/me/shop";

/// What a repository holds at its root, as the host hands it over.
#[derive(Clone, Copy, Default)]
struct Fixture {
    names: &'static str,
    package: &'static str,
    processes: &'static str,
    dockerfile: &'static str,
    compose: &'static str,
}

const PAGES: Fixture = Fixture {
    names: "index.html",
    package: "",
    processes: "",
    dockerfile: "",
    compose: "",
};
const NEXT: Fixture = Fixture {
    names: "package.json package-lock.json",
    package: r#"{ "scripts": { "build": "next build", "start": "next start" }, "dependencies": { "next": "16" } }"#,
    ..PAGES
};
const VITE: Fixture = Fixture {
    names: "package.json pnpm-lock.yaml index.html",
    package: r#"{ "scripts": { "build": "vite build", "start": "vite" }, "devDependencies": { "vite": "8" } }"#,
    ..PAGES
};
const DOCKERFILE: Fixture = Fixture {
    names: "Dockerfile",
    dockerfile: "FROM node AS build\nEXPOSE 9229\nFROM node:24\nexpose 3000/tcp 53/udp\nCMD node .",
    ..PAGES
};
const COMPOSE: Fixture = Fixture {
    names: "compose.yaml",
    compose: r#"{ "services": { "web": { "image": "a", "ports": ["127.0.0.1:${PORT:-80}:8080/tcp"] }, "db": { "image": "b", "expose": [5432] } } }"#,
    ..PAGES
};
const PROCFILE: Fixture = Fixture {
    names: "Procfile package.json",
    package: r#"{ "scripts": { "start": "node .", "queue": "node queue.js" } }"#,
    processes: "web: npm start\nworker: npm run queue\nclock: node clock.js",
    ..PAGES
};
const FLAKE: Fixture = Fixture {
    names: "flake.nix",
    ..PAGES
};

fn told(fixture: Fixture) -> Result<String, String> {
    let names = fixture.names.replace(' ', "\n");
    let parts = [
        &names,
        fixture.package,
        fixture.processes,
        fixture.dockerfile,
        fixture.compose,
    ];
    read(&parts.join("\0"), "shop", SOURCE, "main")
}

fn lines(text: &str, key: &str) -> Vec<String> {
    let of = text.lines().filter_map(|line| line.strip_prefix(key));
    of.map(String::from).collect()
}

#[test]
fn one_kind_gives_its_plan() {
    for (fixture, kind, changes) in [
        (PAGES, "site -", "create site shop {} main"),
        (NEXT, "node Next.js", "create node shop {} main"),
        (VITE, "site Vite", "create site shop {} main"),
        (
            DOCKERFILE,
            "dockerfile 3000",
            "create dockerfile shop {} main 3000",
        ),
        (
            COMPOSE,
            "compose web:8080",
            "create compose shop {} main web 8080",
        ),
        (
            PROCFILE,
            "procfile -",
            "create node shop {} main + schedule shop queue always",
        ),
    ] {
        let told = told(fixture).unwrap();
        let action = format!("together shop + {}", changes.replace("{}", SOURCE));
        assert_eq!(lines(&told, "kind="), [kind], "{told}");
        assert_eq!(
            lines(&told, "action="),
            std::slice::from_ref(&action),
            "{told}"
        );
        assert!(lines(&told, "choice=").is_empty() && lines(&told, "note=").is_empty());
        assert_eq!(action.parse::<Action>().unwrap().to_string(), action);
    }
    assert_eq!(lines(&told(PROCFILE).unwrap(), "left="), ["3 type"]);
}

#[test]
fn several_kinds_are_all_told_and_none_is_taken() {
    let both = Fixture {
        names: "Dockerfile compose.yaml package.json package-lock.json flake.nix",
        dockerfile: DOCKERFILE.dockerfile,
        compose: COMPOSE.compose,
        ..NEXT
    };
    let told_both = told(both).unwrap();
    let choices = ["node Next.js", "dockerfile 3000", "compose web:8080"];
    assert_eq!(lines(&told_both, "choice="), choices);
    assert_eq!(lines(&told_both, "plan=").len(), choices.len());
    assert_eq!(lines(&told_both, "unhandled="), ["flake.nix"]);
    assert!(!told_both.contains("action="), "{told_both}");
    for plan in lines(&told_both, "plan=") {
        assert!(plan.parse::<Action>().is_ok(), "{plan}");
    }

    let served = Fixture {
        package: r#"{ "scripts": { "build": "vite build", "start": "node server.js" }, "devDependencies": { "vite": "8" } }"#,
        ..VITE
    };
    let choices = lines(&told(served).unwrap(), "choice=");
    assert_eq!(choices, ["node Vite", "site Vite"]);

    let ports = Fixture {
        dockerfile: "FROM a\nEXPOSE 80 443",
        ..DOCKERFILE
    };
    let choices = lines(&told(ports).unwrap(), "choice=");
    assert_eq!(choices, ["dockerfile 80", "dockerfile 443"]);
}

#[test]
fn what_cannot_be_made_is_named() {
    for (fixture, words) in [
        (FLAKE, "flake.nix is not handled yet"),
        (
            Fixture {
                names: "requirements.txt go.mod",
                ..PAGES
            },
            "Python is not handled yet; Go is not handled yet",
        ),
        (
            Fixture { names: "", ..PAGES },
            "nothing else this host knows",
        ),
        (
            Fixture {
                names: "package.json",
                ..NEXT
            },
            "one lock file",
        ),
        (
            Fixture {
                names: "package.json yarn.lock pnpm-lock.yaml",
                ..VITE
            },
            "one lock file",
        ),
        (
            Fixture {
                package: r#"{ "scripts": { "build": "tsc" } }"#,
                ..NEXT
            },
            "no start script",
        ),
        (
            Fixture {
                package: "[",
                ..NEXT
            },
            "package.json cannot be read",
        ),
        (
            Fixture {
                compose: r#"{ "services": { "db": { "ports": ["8000-8010:8000-8010", "53:53/udp"] } } }"#,
                ..COMPOSE
            },
            "publishes no port",
        ),
        (
            Fixture {
                compose: "",
                ..COMPOSE
            },
            "publishes no port",
        ),
        (
            Fixture {
                compose: r#"{ "services": { "web 80 + remove wiki": { "ports": [80] } } }"#,
                ..COMPOSE
            },
            "publishes no port",
        ),
        (
            Fixture {
                names: "Procfile",
                package: "",
                ..PROCFILE
            },
            "beside a package.json",
        ),
    ] {
        let reason = told(fixture).unwrap_err();
        assert!(reason.contains(words), "{}: {reason}", fixture.names);
    }
    assert!(read("index.html", "shop", SOURCE, "main").is_err());
}

#[test]
fn what_is_supposed_or_left_out_is_told() {
    let silent = Fixture {
        dockerfile: "FROM nginx",
        ..DOCKERFILE
    };
    let told_silent = told(silent).unwrap();
    assert_eq!(lines(&told_silent, "note="), ["port"]);
    assert!(told_silent.ends_with("main 8080"), "{told_silent}");

    let many = Fixture {
        dockerfile: "EXPOSE 1 2 3 4 5 6 7 8 9 10 11 12",
        ..DOCKERFILE
    };
    let told_many = told(many).unwrap();
    assert_eq!(lines(&told_many, "choice=").len(), 10);
    assert_eq!(lines(&told_many, "note="), ["more"]);

    let docs = Fixture {
        names: "package.json package-lock.json",
        package: r#"{ "scripts": { "build": "docusaurus build", "start": "docusaurus start" }, "dependencies": { "@docusaurus/core": "4" } }"#,
        ..PAGES
    };
    assert!(told(docs).unwrap().ends_with("+ recipe shop result=build"));
}
