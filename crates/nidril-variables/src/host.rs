use crate::{
    file::{self, Style},
    seal::HostKey,
    text,
};
use rustix::fs::OFlags;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

const MAX_REQUEST: u64 = 8 * 1024;
const MAX_FILE: u64 = 256 * 1024;
const PRIVATE: u32 = 0o600;
const SHARED: u32 = 0o640;
/// How long an answer waits for the one who asked.
const KEPT: Duration = Duration::from_secs(600);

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
}

pub type Apps = BTreeMap<String, App>;

pub struct Host {
    pub apps: Apps,
    pub base: PathBuf,
    pub key: HostKey,
    pub systemctl: PathBuf,
}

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

    /// Returns the application whose variables changed.
    fn apply(&self, request: &str) -> Result<String, String> {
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
        let content = Self::current(app)?;
        if app.unit.is_none() {
            self.suits_all(name, variable, value.as_deref())?;
        }
        let next = match (words[0], &value) {
            ("import", Some(values)) => Self::imported(content, app.style, variable, values)?,
            _ => file::with(&content, app.style, variable, value.as_deref())?,
        };
        write(&app.file, next.as_bytes(), PRIVATE)
            .map_err(|e| format!("variables not written: {}", e.kind()))?;
        Ok(name.into())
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

    /// The public key and the names, never a value.
    pub fn report(&self) -> io::Result<()> {
        let mut lines = vec![format!("key={}", text::encode(self.key.public()))];
        for (name, app) in &self.apps {
            let kind = if app.unit.is_some() { "app" } else { "group" };
            lines.push(format!("{kind} {name}"));
            lines.extend(
                app.groups
                    .iter()
                    .map(|group| format!("from {name} {group}")),
            );
            if app.together.is_some() && self.joined(app).is_err() {
                lines.push(format!("apart {name}"));
            }
            let Ok(content) = Self::current(app) else {
                lines.push(format!("unreadable {name}"));
                continue;
            };
            let names = file::names(&content, app.style);
            lines.extend(
                names
                    .iter()
                    .map(|variable| format!("set {name} {variable}")),
            );
        }
        write(
            &self.base.join("status"),
            (lines.join("\n") + "\n").as_bytes(),
            SHARED,
        )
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
                .and_then(|content| self.apply(&content));
            if let Ok(name) = &outcome {
                changed.insert(name.clone());
            }
            if let Some(id) = id {
                answers.push((id.to_string(), outcome));
            }
        }
        changed.extend(self.join());
        self.report()?;
        for (id, outcome) in &answers {
            let outcome = outcome
                .as_ref()
                .map(|_| "written, what reads it restarts if it was running");
            self.answer(id, outcome.map_err(String::as_str))?;
        }
        for name in &changed {
            self.restart(name);
        }
        Ok(())
    }
}
