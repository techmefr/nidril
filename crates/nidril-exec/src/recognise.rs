//! What a repository without a `nidril.json` is, from the files at its root. They
//! are read, nothing of them is run. One kind gives its plan; several are all told,
//! and a person chooses; none is an answer too, with what was met.

use crate::{
    declare::{is_entry, port_of},
    procfile,
    proposal::{together, MOST_BYTES},
};
use nidril_core::detect::{fitting, Builder};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// The names, then `package.json`, the Procfile, the Dockerfile and the Compose
/// file as JSON, on the standard input. A file that is not there is empty.
const PARTS: usize = 5;
pub const MOST_READ: u64 = 16 * MOST_BYTES;
const MOST_CHOICES: usize = 10;
/// The one an image is also given as PORT.
const USUAL_PORT: u16 = 8080;
const USUAL_RESULT: &str = "dist";
const LOCKS: [&str; 3] = ["package-lock.json", "pnpm-lock.yaml", "yarn.lock"];
const LANGUAGES: [(&str, &[&str]); 6] = [
    (
        "Python",
        &["requirements.txt", "pyproject.toml", "Pipfile", "setup.py"],
    ),
    ("Go", &["go.mod"]),
    ("Rust", &["Cargo.toml"]),
    ("Ruby", &["Gemfile"]),
    ("PHP", &["composer.json"]),
    ("Java", &["pom.xml", "build.gradle", "build.gradle.kts"]),
];

enum Makes {
    /// Something that answers by itself, once started.
    Server,
    /// Pages in this folder, and the command that only serves them while writing.
    Pages(&'static str, &'static str),
}

/// The first that is a dependency says what the project is: what others are made
/// with comes last.
const FRAMEWORKS: [(&str, &str, Makes); 20] = [
    (
        "@sveltejs/adapter-static",
        "SvelteKit",
        Makes::Pages("build", "vite"),
    ),
    ("@sveltejs/kit", "SvelteKit", Makes::Server),
    ("@astrojs/node", "Astro", Makes::Server),
    ("next", "Next.js", Makes::Server),
    ("nuxt", "Nuxt", Makes::Server),
    ("@remix-run/node", "Remix", Makes::Server),
    ("@react-router/node", "React-Router", Makes::Server),
    ("@nestjs/core", "NestJS", Makes::Server),
    (
        "@docusaurus/core",
        "Docusaurus",
        Makes::Pages("build", "docusaurus"),
    ),
    ("gatsby", "Gatsby", Makes::Pages("public", "gatsby")),
    ("astro", "Astro", Makes::Pages("dist", "astro")),
    (
        "@11ty/eleventy",
        "Eleventy",
        Makes::Pages("_site", "eleventy"),
    ),
    (
        "react-scripts",
        "Create-React-App",
        Makes::Pages("build", "react-scripts"),
    ),
    (
        "@vue/cli-service",
        "Vue-CLI",
        Makes::Pages("dist", "vue-cli-service"),
    ),
    ("vite", "Vite", Makes::Pages("dist", "vite")),
    ("parcel", "Parcel", Makes::Pages("dist", "parcel")),
    ("express", "Express", Makes::Server),
    ("fastify", "Fastify", Makes::Server),
    ("koa", "Koa", Makes::Server),
    ("hono", "Hono", Makes::Server),
];

#[derive(Default, Deserialize)]
struct Package {
    #[serde(default)]
    scripts: BTreeMap<String, String>,
    #[serde(default)]
    dependencies: BTreeMap<String, Value>,
    #[serde(default, rename = "devDependencies")]
    others: BTreeMap<String, Value>,
}

/// What kept a file from being taken, or was supposed for want of better.
#[derive(Clone, Copy, PartialEq)]
enum Note {
    Lock,
    Package,
    Procfile,
    Compose,
    Port,
    More,
}

impl Note {
    fn word(self) -> &'static str {
        match self {
            Self::Lock => "lock",
            Self::Package => "package",
            Self::Procfile => "procfile",
            Self::Compose => "compose",
            Self::Port => "port",
            Self::More => "more",
        }
    }

    fn reason(self) -> &'static str {
        match self {
            Self::Lock => "package.json needs one lock file, of npm, pnpm or yarn",
            Self::Package => {
                "package.json has no start script, and no build script of a framework known here"
            }
            Self::Procfile => "the Procfile cannot be taken",
            Self::Compose => "the Compose file publishes no port that can be read",
            Self::Port => "no port is written in the Dockerfile",
            Self::More => "there are more ports than can be shown",
        }
    }
}

struct Choice {
    kind: &'static str,
    detail: String,
    /// The lines that go with it, its action apart.
    told: Vec<String>,
    action: String,
}

struct Asked<'a> {
    name: &'a str,
    source: &'a str,
    branch: &'a str,
    choices: Vec<Choice>,
    notes: Vec<Note>,
}

impl Asked<'_> {
    fn note(&mut self, note: Note) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    fn offer(
        &mut self,
        kind: &'static str,
        file: &str,
        detail: &str,
        changes: &[String],
    ) -> Result<(), String> {
        if self.choices.len() == MOST_CHOICES {
            self.note(Note::More);
            return Ok(());
        }
        let action = together(file, self.name, changes)?;
        self.choices.push(Choice {
            kind,
            detail: detail.into(),
            told: Vec::new(),
            action,
        });
        Ok(())
    }

    /// Whether the Procfile says it all of this project.
    fn processes(&mut self, text: &str, package: &str) -> Result<(), String> {
        if package.is_empty() {
            return Err("a Procfile is only read beside a package.json".into());
        }
        let both = format!("{text}{}{package}", procfile::BETWEEN);
        let told = procfile::read(&both, self.name, self.source, self.branch)?;
        let (told, action) = told
            .rsplit_once("\naction=")
            .ok_or("the Procfile cannot be taken")?;
        self.choices.push(Choice {
            kind: "procfile",
            detail: "-".into(),
            told: told.lines().map(String::from).collect(),
            action: action.into(),
        });
        Ok(())
    }

    fn package(&mut self, text: &str, locks: usize) -> Result<(), String> {
        const FILE: &str = "package.json";
        let package: Package =
            serde_json::from_str(text).map_err(|_| format!("{FILE} cannot be read"))?;
        let framework = FRAMEWORKS.iter().find(|(name, ..)| {
            package.dependencies.contains_key(*name) || package.others.contains_key(*name)
        });
        let label = framework.map_or("-", |(_, label, _)| label);
        let pages = match framework {
            Some((_, _, Makes::Pages(result, tool))) => Some((*result, *tool)),
            _ => None,
        };
        let start = package.scripts.get("start");
        let is_server = start.is_some_and(|line| pages.is_none_or(|(_, tool)| !runs(line, tool)));
        let pages = pages.filter(|_| package.scripts.contains_key("build"));
        if !is_server && pages.is_none() {
            self.note(Note::Package);
            return Ok(());
        }
        // A site is only built from one; an application takes the first it knows.
        if locks == 0 || (locks > 1 && !is_server) {
            self.note(Note::Lock);
            return Ok(());
        }
        let Self {
            name,
            source,
            branch,
            ..
        } = *self;
        if is_server {
            let made = format!("create node {name} {source} {branch}");
            self.offer("node", FILE, label, &[made])?;
        }
        let Some((result, _)) = pages else {
            return Ok(());
        };
        if locks > 1 {
            self.note(Note::Lock);
            return Ok(());
        }
        let mut changes = vec![format!("create site {name} {source} {branch}")];
        if result != USUAL_RESULT {
            changes.push(format!("recipe {name} result={result}"));
        }
        self.offer("site", FILE, label, &changes)
    }

    fn dockerfile(&mut self, text: &str) -> Result<(), String> {
        let mut ports = exposed(text);
        if ports.is_empty() {
            self.note(Note::Port);
            ports.push(USUAL_PORT);
        }
        for port in ports {
            let (name, source, branch) = (self.name, self.source, self.branch);
            let made = format!("create dockerfile {name} {source} {branch} {port}");
            self.offer("dockerfile", "Dockerfile", &port.to_string(), &[made])?;
        }
        Ok(())
    }

    fn compose(&mut self, text: &str) -> Result<(), String> {
        let answering = published(text);
        if answering.is_empty() {
            self.note(Note::Compose);
        }
        for (entry, port) in answering {
            let (name, source, branch) = (self.name, self.source, self.branch);
            let made = format!("create compose {name} {source} {branch} {entry} {port}");
            self.offer(
                "compose",
                "the Compose file",
                &format!("{entry}:{port}"),
                &[made],
            )?;
        }
        Ok(())
    }
}

/// Whether the last command of a script is this tool.
fn runs(line: &str, tool: &str) -> bool {
    let last = line.rsplit("&&").next().unwrap_or(line);
    let mut words = last
        .split_whitespace()
        .skip_while(|word| word.contains('=') || *word == "npx");
    words.next() == Some(tool)
}

fn tcp(text: &str) -> Option<u16> {
    port_of(text.strip_suffix("/tcp").unwrap_or(text))
}

/// The ports the last stage of a Dockerfile says it listens on.
fn exposed(text: &str) -> Vec<u16> {
    let mut ports = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let word = words.next().unwrap_or_default();
        if word.eq_ignore_ascii_case("from") {
            ports.clear();
        }
        if !word.eq_ignore_ascii_case("expose") {
            continue;
        }
        for port in words.filter_map(tcp) {
            if !ports.contains(&port) {
                ports.push(port);
            }
        }
    }
    ports
}

/// The port of the container in one line of `ports`, short or long.
fn target(port: &Value) -> Option<u16> {
    match port {
        Value::Number(number) => tcp(&number.to_string()),
        Value::String(text) => tcp(text.rsplit(':').next()?),
        Value::Object(long) => match long.get("protocol").and_then(Value::as_str) {
            None | Some("tcp") => target(long.get("target")?),
            _ => None,
        },
        _ => None,
    }
}

/// The services that publish a port, with it: those meant to be reached.
fn published(text: &str) -> Vec<(String, u16)> {
    let Ok(file) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let services = file["services"].as_object().into_iter().flatten();
    for (name, service) in services.filter(|(name, _)| is_entry(name)) {
        for port in service["ports"].as_array().into_iter().flatten() {
            let one = target(port).map(|port| (name.clone(), port));
            found.extend(one.filter(|one| !found.contains(one)));
        }
    }
    found
}

fn nothing(unhandled: &[&str], notes: &[Note]) -> String {
    let mut reasons: Vec<String> = unhandled
        .iter()
        .map(|what| format!("{what} is not handled yet"))
        .collect();
    reasons.extend(notes.iter().map(|note| note.reason().to_string()));
    match reasons.is_empty() {
        true => {
            "no nidril.json at the root of this branch, and nothing else this host knows".into()
        }
        false => format!(
            "nothing can be created from this branch: {}",
            reasons.join("; ")
        ),
    }
}

/// What this repository is, and what each way to run it would do.
///
/// # Errors
/// When nothing of it can be created, which says what was met.
pub fn read(text: &str, name: &str, source: &str, branch: &str) -> Result<String, String> {
    let parts: Vec<&str> = text.split(procfile::BETWEEN).collect();
    let [names, package, processes, dockerfile, compose] = parts[..] else {
        return Err(format!("{PARTS} parts are expected"));
    };
    let names: Vec<&str> = names.lines().collect();
    let has = |name: &str| names.contains(&name);
    let mut asked = Asked {
        name,
        source,
        branch,
        choices: Vec::new(),
        notes: Vec::new(),
    };
    let mut unhandled = Vec::new();
    let mut refused = None;
    if has(procfile::FILE) {
        refused = asked.processes(processes, package).err();
        if refused.is_some() {
            asked.note(Note::Procfile);
        }
    }
    if has("package.json") && asked.choices.is_empty() {
        let locks = LOCKS.iter().filter(|lock| has(lock)).count();
        asked.package(package, locks)?;
    }
    for builder in fitting(&names) {
        match builder {
            Builder::Dockerfile => asked.dockerfile(dockerfile)?,
            Builder::Compose => asked.compose(compose)?,
            // Beside a package.json, this page is one of its sources.
            Builder::Static if has("package.json") => {}
            Builder::Static => {
                let made = format!("create site {name} {source} {branch}");
                asked.offer("site", "index.html", "-", &[made])?;
            }
            Builder::Flake => unhandled.push("flake.nix"),
            Builder::Railpack => unhandled.push("Railpack"),
            Builder::Nixpacks => unhandled.push("Nixpacks"),
            Builder::Buildpacks => unhandled.push("Buildpacks"),
        }
    }
    let spoken = LANGUAGES
        .iter()
        .filter(|(_, files)| files.iter().any(|file| has(file)));
    unhandled.extend(spoken.map(|(language, _)| *language));
    let Asked { choices, notes, .. } = asked;
    if choices.is_empty() {
        return Err(match refused {
            Some(reason) if unhandled.is_empty() => reason,
            _ => nothing(&unhandled, &notes),
        });
    }
    let (key, plan) = match choices.len() {
        1 => ("kind", "action"),
        _ => ("choice", "plan"),
    };
    let mut lines: Vec<String> = unhandled
        .iter()
        .map(|what| format!("unhandled={what}"))
        .collect();
    lines.extend(notes.iter().map(|note| format!("note={}", note.word())));
    for choice in choices {
        lines.push(format!("{key}={} {}", choice.kind, choice.detail));
        lines.extend(choice.told);
        lines.push(format!("{plan}={}", choice.action));
    }
    Ok(lines.join("\n"))
}
