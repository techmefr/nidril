use crate::{
    ends::{self, Ends},
    file::{self, Style},
    seal::HostKey,
    text,
};
use nidril_core::environment_file::{is_public, is_secret_key};
use rustix::fs::OFlags;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

const MAX_REQUEST: u64 = 8 * 1024;
const MAX_FILE: u64 = 256 * 1024;
/// The role of a visitor nobody knows.
const ANYONE: &str = "anon";
const NOT_SET: &str = "this variable is not set";
const PRIVATE: u32 = 0o600;
const SHARED: u32 = 0o640;
/// In a folder that only who publishes may enter.
const TOLD: u32 = 0o644;
/// Half seconds left to a vault that does not answer: someone waits behind a screen.
const VAULT_TRIES: &str = "6";
/// How long an answer waits for the one who asked.
const KEPT: Duration = Duration::from_secs(600);

/// What is handed to the builds of an application.
#[derive(Debug, Deserialize)]
struct Build {
    file: PathBuf,
    /// All of them, for what has no other moment to read them. Otherwise only
    /// those whose name says that they are for everyone.
    every: bool,
}

/// A variable of another application, under a name of its own.
#[derive(Debug, Deserialize)]
struct Borrowed {
    owner: String,
    from: String,
}

#[derive(Debug, Deserialize)]
pub struct App {
    file: PathBuf,
    style: Style,
    /// Restarted to take the new value. With a `*`, all those that run.
    /// Without one, it is a group that others take their variables from.
    #[serde(default)]
    unit: Option<String>,
    /// Groups given before its own variables. For a same name, the last one
    /// prevails, and its own over them all.
    #[serde(default)]
    groups: Vec<String>,
    /// Where all of them are written together, when it takes groups.
    #[serde(default)]
    together: Option<PathBuf>,
    /// Reads the variables too, and is left alone while it publishes.
    #[serde(default)]
    publisher: Option<String>,
    /// Given over those of its groups, by name.
    #[serde(default)]
    borrowed: BTreeMap<String, Borrowed>,
    /// What the host itself knows, such as where another application answers.
    #[serde(default)]
    known: BTreeMap<String, String>,
    #[serde(default)]
    build: Option<Build>,
    /// The command that keeps its variables, instead of the file. Those already
    /// in the file stay there until they are set again.
    #[serde(default)]
    vault: Option<PathBuf>,
    /// Where the names it is given by a store of another place are told.
    #[serde(default)]
    outside: Option<PathBuf>,
    /// Where who publishes it reads until when what it is given is good.
    #[serde(default)]
    ends: Option<PathBuf>,
}

pub type Apps = BTreeMap<String, App>;

pub struct Host {
    pub apps: Apps,
    pub base: PathBuf,
    pub key: HostKey,
    pub systemctl: PathBuf,
    /// Counted from 1970.
    pub today: u64,
}

/// By the name it is given under: whose variable it is, and its name there.
type Origins<'a> = BTreeMap<&'a str, (&'a str, &'a str)>;
/// What an application has under names of its own. Nothing when it was not read.
type Known = BTreeMap<String, Option<Vec<String>>>;

const WRITTEN: &str = "written, what reads it restarts if it was running";
const NOTED: &str = "noted, what runs goes on and only new publications are refused";

fn write(path: &Path, content: &[u8], mode: u32) -> io::Result<()> {
    let next = path.with_extension("next");
    let _ = fs::remove_file(&next);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE)
        .open(&next)?;
    file.write_all(content)?;
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    file.sync_all()?;
    fs::rename(&next, path)
}

/// The key of this host, made the first time.
pub fn key(path: &Path) -> io::Result<HostKey> {
    let broken = |_| io::Error::other("the key of this host is not usable");
    match fs::read(path) {
        Ok(der) => HostKey::from_der(&der).map_err(broken),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let key = HostKey::generate().map_err(broken)?;
            write(path, &key.to_der().map_err(broken)?, PRIVATE)?;
            Ok(key)
        }
        Err(e) => Err(e),
    }
}

/// Requests come from a less trusted account: no link is followed.
fn request(path: &Path) -> io::Result<String> {
    let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits().cast_signed())
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut content = String::new();
    file.take(MAX_REQUEST).read_to_string(&mut content)?;
    Ok(content)
}

/// A signed token says in clear which role it gives.
fn opens_everything(value: &str) -> bool {
    let claims = value.split('.').nth(1).and_then(text::decode);
    let claims =
        claims.and_then(|claims| serde_json::from_slice::<serde_json::Value>(&claims).ok());
    claims.is_some_and(|claims| claims["role"].as_str().is_some_and(|role| role != ANYONE))
}

impl Host {
    fn current(app: &App) -> Result<String, String> {
        match fs::File::open(&app.file) {
            Ok(file) => {
                let mut content = String::new();
                file.take(MAX_FILE)
                    .read_to_string(&mut content)
                    .map_err(|e| format!("variables unreadable: {}", e.kind()))?;
                if content.len() as u64 == MAX_FILE {
                    return Err("the variables file is too large".into());
                }
                Ok(content)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(format!("variables unreadable: {}", e.kind())),
        }
    }

    /// The names were sealed with the values, which hold on one line each. All of
    /// them are taken, or none.
    fn imported(
        content: String,
        style: Style,
        names: &str,
        values: &str,
    ) -> Result<String, String> {
        let names: Vec<&str> = names.split(',').collect();
        let values: Vec<&str> = values.split('\n').collect();
        if names.len() != values.len() {
            return Err("there is not one value for each name".into());
        }
        names
            .iter()
            .zip(values)
            .try_fold(content, |content, (name, value)| {
                file::with(&content, style, name, Some(value))
                    .map_err(|reason| format!("{name}: {reason}; nothing was changed"))
            })
    }

    fn ends_file(&self) -> PathBuf {
        self.base.join("ends.json")
    }

    /// One that cannot be read stops everything: nothing would be refused any more.
    fn ends(&self) -> io::Result<Ends> {
        match fs::read(self.ends_file()) {
            Ok(text) => Ok(serde_json::from_slice(&text)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Ends::new()),
            Err(e) => Err(e),
        }
    }

    /// Says until when a variable is good. Nothing restarts, and no value is read.
    fn bound(&self, ends: &mut Ends, words: &[&str]) -> Option<Result<(), String>> {
        let (["until", name, variable, ..] | ["revoke", name, variable]) = words else {
            return None;
        };
        let Some(app) = self.apps.get(*name).filter(|_| !name.contains('@')) else {
            return Some(Err("no application of this name takes variables".into()));
        };
        let known = match Self::own_names(app, name) {
            Ok(known) => known,
            Err(reason) => return Some(Err(reason)),
        };
        if !known.iter().any(|one| one == variable) {
            return Some(Err(NOT_SET.into()));
        }
        Some(match words {
            ["until", _, _, last, days] => {
                ends::limit(ends, (name, variable), (last, days), self.today).map_err(String::from)
            }
            ["revoke", ..] => {
                ends::revoke(ends, name, variable, self.today);
                Ok(())
            }
            _ => Err("not a request".into()),
        })
    }

    /// A value that was replaced or removed takes its end with it.
    fn renew(&self, ends: &mut Ends, request: &str) {
        let words: Vec<&str> = request.trim_end().split(' ').collect();
        match words.as_slice() {
            ["set" | "import", name, variables, _] => variables
                .split(',')
                .for_each(|one| ends::replaced(ends, name, one, self.today)),
            ["unset", name, variable] => {
                if let Some(names) = ends.get_mut(*name) {
                    names.remove(*variable);
                }
            }
            _ => {}
        }
    }

    /// Returns the application whose variables changed.
    fn apply(&self, request: &str) -> Result<(String, bool), String> {
        let words: Vec<&str> = request.trim_end().split(' ').collect();
        let (name, variable, sealed) = match words.as_slice() {
            ["set" | "import", name, variable, sealed] => (*name, *variable, Some(*sealed)),
            ["unset", name, variable] => (*name, *variable, None),
            _ => return Err("not a request".into()),
        };
        let app = self
            .apps
            .get(name)
            .ok_or("no application of this name takes variables")?;
        let value = match sealed {
            None => None,
            Some(sealed) => {
                let opened = text::decode(sealed)
                    .and_then(|sealed| self.key.open(name, variable, &sealed).ok())
                    .ok_or("not sealed for this host, this application and this name")?;
                Some(String::from_utf8(opened).map_err(|_| "a value is text")?)
            }
        };
        if app.unit.is_none() {
            self.suits_all(name, variable, value.as_deref())?;
        }
        if let Some(vault) = &app.vault {
            // A build reads the file, and what anyone can read has nothing to hide.
            let is_open = variable.split(',').all(is_public);
            if !is_open || value.is_none() {
                Self::keep(app, vault, name, variable, value.as_deref())?;
                return Ok((name.into(), false));
            }
            // One the vault still had would be read in place of the new one.
            for one in variable.split(',') {
                match Self::keep(app, vault, name, one, None) {
                    Err(reason) if reason != NOT_SET => return Err(reason),
                    _ => {}
                }
            }
        }
        let content = Self::current(app)?;
        let next = match (words[0], &value) {
            ("import", Some(values)) => Self::imported(content, app.style, variable, values)?,
            _ => file::with(&content, app.style, variable, value.as_deref())?,
        };
        write(&app.file, next.as_bytes(), PRIVATE)
            .map_err(|e| format!("variables not written: {}", e.kind()))?;
        Ok((name.into(), true))
    }

    /// In the vault, and no longer in the file.
    fn keep(
        app: &App,
        vault: &Path,
        name: &str,
        variables: &str,
        values: Option<&str>,
    ) -> Result<(), String> {
        let before = Self::current(app)?;
        let written = file::names(&before, app.style);
        let names: Vec<&str> = variables.split(',').collect();
        let asked: BTreeMap<&str, Option<&str>> = if let Some(values) = values {
            Self::imported(String::new(), app.style, variables, values)?;
            names
                .iter()
                .copied()
                .zip(values.split('\n').map(Some))
                .collect()
        } else {
            let kept = Self::pass(vault, &["list", name], "")?;
            let is_known = |one: &str| one == variables;
            if !kept.lines().any(is_known) && !written.iter().any(|one| is_known(one)) {
                return Err(NOT_SET.into());
            }
            [(variables, None)].into()
        };
        let asked = serde_json::to_string(&asked).map_err(|_| "not a request")?;
        let left = names
            .iter()
            .filter(|name| written.iter().any(|one| one == *name))
            .try_fold(before.clone(), |content, variable| {
                file::with(&content, app.style, variable, None)
            })?;
        // Out of the file first: what starts again must not find the old one.
        // If the vault then refuses, the file is as it was.
        let save = |content: &str| {
            write(&app.file, content.as_bytes(), PRIVATE)
                .map_err(|e| format!("variables not written: {}", e.kind()))
        };
        if left != before {
            save(&left)?;
        }
        let kept = Self::pass(vault, &["merge", name], &asked);
        if kept.is_err() && left != before {
            save(&before)?;
        }
        kept.map(|_| ())
    }

    fn pass(vault: &Path, words: &[&str], given: &str) -> Result<String, String> {
        let lost = |_| "the vault cannot be reached, nothing changed".to_string();
        let mut child = Command::new(vault)
            .args(words)
            .env("NIDRIL_VAULT_TRIES", VAULT_TRIES)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(lost)?;
        if let Some(mut input) = child.stdin.take() {
            // One that stops before the end says why on its own.
            let _ = input.write_all(given.as_bytes());
        }
        let output = child.wait_with_output().map_err(lost)?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into());
        }
        let said = String::from_utf8_lossy(&output.stderr);
        let reason = said.lines().last().unwrap_or_default();
        Err(if reason.is_empty() {
            "the vault refused it, nothing changed".into()
        } else {
            reason.into()
        })
    }

    /// Left where it is when everyone would read a key with every right.
    fn lent(&self, name: &str, one: &Borrowed) -> Result<String, String> {
        let Borrowed { owner, from } = one;
        let app = self.apps.get(owner).ok_or("an application is missing")?;
        let value = file::read(&Self::current(app)?, app.style)
            .into_iter()
            .find_map(|(name, value)| (name == *from).then_some(value))
            .ok_or(format!("{owner} has no {from} to give"))?;
        if is_public(name) && (is_secret_key(&value) || opens_everything(&value)) {
            return Err(format!("{from} of {owner} is a secret key"));
        }
        Ok(value)
    }

    /// Everything an application is given, in the way it reads it.
    fn joined(&self, app: &App) -> Result<String, String> {
        let own = Self::current(app)?;
        let names = file::names(&own, app.style);
        let mut given = BTreeMap::new();
        for group in &app.groups {
            let group = self.apps.get(group).ok_or("a group is missing")?;
            given.extend(file::values(&Self::current(group)?));
        }
        given.extend(app.known.clone());
        for (name, one) in &app.borrowed {
            given.insert(name.clone(), self.lent(name, one)?);
        }
        given.retain(|name, _| !names.contains(name) && !file::is_reserved(name));
        given
            .iter()
            .try_fold(String::new(), |text, (name, value)| {
                file::with(&text, app.style, name, Some(value))
                    .map_err(|reason| format!("{name}: {reason}"))
            })
            .map(|text| text + &own)
    }

    /// Returns the applications that are now given something else.
    fn join(&self) -> BTreeSet<String> {
        let mut changed = BTreeSet::new();
        for (name, app) in &self.apps {
            let Some(path) = &app.together else {
                continue;
            };
            let next = match self.joined(app) {
                Ok(next) => next,
                Err(reason) => {
                    eprintln!("{name} keeps the variables it had: {reason}");
                    continue;
                }
            };
            let now = fs::read_to_string(path).ok();
            if now.as_ref() == Some(&next) {
                continue;
            }
            let is_new = now.unwrap_or_default() != next;
            match write(path, next.as_bytes(), PRIVATE) {
                Ok(()) => {
                    changed.extend(is_new.then(|| name.clone()));
                }
                Err(e) => eprintln!("the variables of {name} were not written: {}", e.kind()),
            }
        }
        changed
    }

    /// Written apart for what builds: it never holds the file of the application.
    /// Returns whose builds are now given something else.
    fn hand_to_builds(&self) -> BTreeSet<String> {
        let mut changed = BTreeSet::new();
        for (name, app) in &self.apps {
            let Some(build) = &app.build else {
                continue;
            };
            let given = match self.joined(app) {
                Ok(given) => file::read(&given, app.style),
                Err(reason) => {
                    eprintln!("the builds of {name} keep the variables they had: {reason}");
                    continue;
                }
            };
            let next: String = given
                .iter()
                .filter(|(variable, _)| build.every || is_public(variable))
                .filter(|(variable, _)| !file::is_reserved(variable))
                .map(|(variable, value)| format!("{variable}={value}\n"))
                .collect();
            if fs::read_to_string(&build.file).unwrap_or_default() == next {
                continue;
            }
            match write(&build.file, next.as_bytes(), PRIVATE) {
                Ok(()) => {
                    changed.insert(name.clone());
                }
                Err(e) => eprintln!("the builds of {name} were not given theirs: {}", e.kind()),
            }
        }
        changed
    }

    /// A value of a group is refused when one of those who take it cannot read it.
    fn suits_all(&self, group: &str, names: &str, values: Option<&str>) -> Result<(), String> {
        let Some(values) = values else {
            return Ok(());
        };
        self.apps
            .iter()
            .filter(|(_, app)| app.groups.iter().any(|one| one == group))
            .try_for_each(|(name, app)| {
                Self::imported(String::new(), app.style, names, values)
                    .map(|_| ())
                    .map_err(|reason| format!("{name}: {reason}"))
            })
    }

    fn systemctl(&self, words: &[&str]) -> Option<String> {
        let output = Command::new(&self.systemctl).args(words).output().ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn is_idle(&self, unit: &str) -> bool {
        let group = self.systemctl(&["show", "-p", "ControlGroup", "--value", unit]);
        group.is_some_and(|group| {
            fs::read_to_string(format!("/sys/fs/cgroup{group}/cgroup.procs"))
                .is_ok_and(|processes| processes.lines().count() <= 1)
        })
    }

    /// What was stopped on purpose stays stopped.
    fn restart(&self, name: &str) {
        let Some(app) = self.apps.get(name) else {
            return;
        };
        let Some(unit) = &app.unit else {
            return;
        };
        if unit.contains('*') {
            let words = ["try-restart", "--no-block", unit];
            if self.systemctl(&words).is_none() {
                eprintln!("{unit} were not restarted");
            }
            return self.tell_publisher(app);
        }
        // What is only built has nothing else to restart.
        if app.publisher.as_ref() == Some(unit) {
            return self.tell_publisher(app);
        }
        let state = self.systemctl(&["show", "-p", "ActiveState", "--value", unit]);
        if state.is_some_and(|state| state != "inactive")
            && self.systemctl(&["restart", "--no-block", unit]).is_none()
        {
            eprintln!("{unit} was not restarted");
        }
        self.tell_publisher(app);
    }

    /// Some read the variables too, to build.
    fn tell_publisher(&self, app: &App) {
        let Some(publisher) = &app.publisher else {
            return;
        };
        if !self.is_idle(publisher) {
            eprintln!("{publisher} is publishing: restart it to give it the variables");
        } else if self.systemctl(&["try-restart", publisher]).is_none() {
            eprintln!("{publisher} was not restarted");
        }
    }

    /// In the file and in the vault.
    fn own_names(app: &App, name: &str) -> Result<Vec<String>, String> {
        let mut names = file::names(&Self::current(app)?, app.style);
        if let Some(vault) = &app.vault {
            let kept = Self::pass(vault, &["list", name], "")?;
            names.extend(kept.lines().map(String::from));
            names.sort();
            names.dedup();
        }
        Ok(names)
    }

    /// Where each variable an application reads comes from, with its name there.
    fn origins<'a>(&'a self, name: &'a str, known: &'a Known) -> Option<Origins<'a>> {
        let app = self.apps.get(name)?;
        let mut origins = Origins::new();
        for group in &app.groups {
            let names = known.get(group)?.as_ref()?;
            origins.extend(
                names
                    .iter()
                    .map(|one| (one.as_str(), (group.as_str(), one.as_str()))),
            );
        }
        origins.retain(|one, _| !app.known.contains_key(*one));
        for (one, Borrowed { owner, from }) in &app.borrowed {
            origins.insert(one, (owner, from));
        }
        let own = known.get(name)?.as_ref()?;
        origins.extend(own.iter().map(|one| (one.as_str(), (name, one.as_str()))));
        Some(origins)
    }

    /// For who publishes: the names that have an end, whose they are, and the end.
    fn tell_ends(&self, ends: &Ends, known: &Known) -> io::Result<()> {
        for (name, app) in &self.apps {
            let Some(path) = &app.ends else {
                continue;
            };
            // What the vault has is not known while it is away: the last word holds.
            let Some(origins) = self.origins(name, known) else {
                continue;
            };
            let next: String = origins
                .iter()
                .filter_map(|(variable, (owner, from))| {
                    let end = ends.get(*owner)?.get(*from)?.bound()?;
                    let owner = if owner == name { "-" } else { owner };
                    Some(format!("{variable} {owner} {end}\n"))
                })
                .collect();
            if fs::read_to_string(path).ok().as_ref() != Some(&next) {
                write(path, next.as_bytes(), TOLD)?;
            }
        }
        Ok(())
    }

    /// Those of a variable or an application that is no longer there mean nothing.
    fn forget_ends(&self, ends: &mut Ends, known: &Known) {
        ends.retain(|name, names| {
            if let Some(Some(known)) = known.get(name) {
                names.retain(|one, _| known.contains(one));
            }
            self.apps.contains_key(name) && !names.is_empty()
        });
    }

    /// The public key and the names, never a value.
    pub fn report(&self, ends: &mut Ends) -> io::Result<Known> {
        let mut lines = vec![
            format!("key={}", text::encode(self.key.public())),
            "dates=on".into(),
        ];
        let mut known = Known::new();
        // One that does not answer is not asked again for each application.
        let mut is_lost = false;
        for (name, app) in &self.apps {
            let kind = if app.unit.is_some() { "app" } else { "group" };
            lines.push(format!("{kind} {name}"));
            lines.extend(
                app.groups
                    .iter()
                    .map(|group| format!("from {name} {group}")),
            );
            if let Some(build) = &app.build {
                let which = if build.every { "every" } else { "public" };
                lines.push(format!("build {name} {which}"));
            }
            lines.extend(app.known.keys().map(|known| format!("lent {name} {known}")));
            lines.extend(
                app.borrowed
                    .keys()
                    .map(|lent| format!("lent {name} {lent}")),
            );
            if app.together.is_some() && self.joined(app).is_err() {
                lines.push(format!("apart {name}"));
            }
            if let Some(told) = &app.outside {
                lines.extend(Self::given_outside(name, told));
            }
            let Ok(content) = Self::current(app) else {
                lines.push(format!("unreadable {name}"));
                known.insert(name.clone(), None);
                continue;
            };
            let mut is_whole = true;
            let mut names = file::names(&content, app.style);
            if let Some(vault) = &app.vault {
                lines.push(format!("vault {name}"));
                let kept = (!is_lost).then(|| Self::pass(vault, &["list", name], ""));
                if let Some(Ok(kept)) = kept {
                    names.extend(kept.lines().map(String::from));
                } else {
                    is_lost = true;
                    is_whole = false;
                    lines.push(format!("unreadable {name}"));
                }
                names.sort();
                names.dedup();
            }
            lines.extend(
                names
                    .iter()
                    .map(|variable| format!("set {name} {variable}")),
            );
            known.insert(name.clone(), is_whole.then_some(names));
        }
        self.forget_ends(ends, &known);
        for (name, names) in &*ends {
            lines.extend(
                names.iter().map(|(variable, end)| {
                    format!("ends {name} {variable} {}", end.line(self.today))
                }),
            );
        }
        write(
            &self.base.join("status"),
            (lines.join("\n") + "\n").as_bytes(),
            SHARED,
        )?;
        Ok(known)
    }

    /// Which store, whether it was read the last time, and the names it gave.
    fn given_outside(name: &str, told: &Path) -> Vec<String> {
        let text = fs::read_to_string(told).unwrap_or_default();
        text.lines()
            .filter_map(
                |line| match line.split(' ').collect::<Vec<_>>().as_slice() {
                    ["store", store, tool, state] => {
                        Some(format!("outside {name} {store} {tool} {state}"))
                    }
                    ["name", variable] if file::is_name(variable) => {
                        Some(format!("given {name} {variable}"))
                    }
                    _ => None,
                },
            )
            .collect()
    }

    fn answer(&self, id: &str, outcome: Result<&str, &str>) -> io::Result<()> {
        let content = match outcome {
            Ok(text) => format!("ok\n{text}\n"),
            Err(reason) => format!("failed\n{reason}\n"),
        };
        write(&self.base.join("done").join(id), content.as_bytes(), SHARED)
    }

    fn forget(&self) -> io::Result<()> {
        for entry in fs::read_dir(self.base.join("done"))? {
            let entry = entry?;
            let age = SystemTime::now().duration_since(entry.metadata()?.modified()?);
            if age.is_ok_and(|age| age > KEPT) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }

    /// Everything that waits, in order. A request is read once, good or bad.
    pub fn run(&self) -> io::Result<()> {
        self.forget()?;
        let mut ends = self.ends()?;
        let mut waiting: Vec<PathBuf> = fs::read_dir(self.base.join("inbox"))?
            .map(|entry| Ok(entry?.path()))
            .collect::<io::Result<_>>()?;
        waiting.sort();
        let mut changed = BTreeSet::new();
        let mut answers = Vec::new();
        for path in waiting {
            let id = path.file_name().and_then(|name| name.to_str());
            let id = id.filter(|id| id.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
            let content = request(&path);
            if fs::symlink_metadata(&path)?.is_dir() {
                fs::remove_dir_all(&path)?;
            } else {
                fs::remove_file(&path)?;
            }
            let outcome = content
                .map_err(|_| "not a request".to_string())
                .and_then(|content| {
                    let words: Vec<&str> = content.trim_end().split(' ').collect();
                    if let Some(noted) = self.bound(&mut ends, &words) {
                        return noted.map(|()| NOTED);
                    }
                    let (name, is_here) = self.apply(&content)?;
                    self.renew(&mut ends, &content);
                    // The vault already restarted what it gave something new.
                    changed.extend(is_here.then_some(name));
                    Ok(WRITTEN)
                });
            if let Some(id) = id {
                answers.push((id.to_string(), outcome));
            }
        }
        changed.extend(self.join());
        let built = self.hand_to_builds();
        let known = self.report(&mut ends)?;
        write(&self.ends_file(), &serde_json::to_vec(&ends)?, PRIVATE)?;
        self.tell_ends(&ends, &known)?;
        for (id, outcome) in &answers {
            self.answer(id, outcome.as_ref().copied().map_err(String::as_str))?;
        }
        for name in &changed {
            self.restart(name);
        }
        for name in built.difference(&changed) {
            if let Some(app) = self.apps.get(name) {
                self.tell_publisher(app);
            }
        }
        Ok(())
    }
}
