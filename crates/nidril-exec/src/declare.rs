//! Applications asked for from the console. Only a fixed shape is written down;
//! the system configuration reads it and checks it again.

use serde_json::{json, Map, Value};
use std::{fmt, fs, io, path::Path};

/// Where ports of declared applications start: two for each.
const FIRST_PORT: u64 = 8600;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Site,
    Node,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::Node => "node",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Change {
    Application {
        kind: Kind,
        name: String,
        source: String,
        branch: String,
        database: bool,
        cache: bool,
    },
    Database(String),
    /// Stop serving it. Databases and files stay on the host.
    Remove(String),
}

/// Short enough to be part of a user name.
fn is_name(name: &str) -> bool {
    name.len() <= 19
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_plain(text: &str) -> bool {
    !text.contains("..")
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c))
}

/// `https://host/owner/name`, without user, query or fragment.
fn is_source(source: &str) -> bool {
    source.len() <= 200
        && source
            .strip_prefix("https://")
            .is_some_and(|rest| is_plain(rest) && repository(source).contains('/'))
}

fn is_branch(branch: &str) -> bool {
    !branch.is_empty() && branch.len() <= 100 && !branch.starts_with(['-', '/']) && is_plain(branch)
}

/// `owner/name`, as the forge sends it.
fn repository(source: &str) -> &str {
    let path = source
        .strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
        .map_or("", |(_, path)| path);
    let path = path.trim_end_matches('/');
    path.strip_suffix(".git").unwrap_or(path)
}

impl Change {
    /// The words after `create`, or `remove`.
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["remove", name] if is_name(name) => Some(Self::Remove((*name).into())),
            ["create", "database", name] if is_name(name) => Some(Self::Database((*name).into())),
            ["create", kind, name, source, branch, options @ ..]
                if is_name(name) && is_source(source) && is_branch(branch) =>
            {
                let kind = match *kind {
                    "site" => Kind::Site,
                    "node" => Kind::Node,
                    _ => return None,
                };
                let known = |option: &&str| matches!(*option, "database" | "cache");
                if !options.iter().all(known) || (kind == Kind::Site && !options.is_empty()) {
                    return None;
                }
                Some(Self::Application {
                    kind,
                    name: (*name).into(),
                    source: (*source).into(),
                    branch: (*branch).into(),
                    database: options.contains(&"database"),
                    cache: options.contains(&"cache"),
                })
            }
            _ => None,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Application { name, .. } | Self::Database(name) | Self::Remove(name) => name,
        }
    }

    /// Write the change into the declarations file, atomically.
    pub(crate) fn write(&self, file: &Path) -> Result<String, String> {
        let mut apps = read(file)?;
        match self {
            Self::Remove(name) => {
                apps.remove(name)
                    .ok_or("nothing declared under this name")?;
            }
            _ if apps.contains_key(self.name()) => return Err("this name is already taken".into()),
            Self::Database(name) => {
                apps.insert(name.clone(), json!({ "kind": "database" }));
            }
            Self::Application {
                kind,
                name,
                source,
                branch,
                database,
                cache,
            } => {
                let taken = apps
                    .values()
                    .filter_map(|app| app["port"].as_u64())
                    .max()
                    .map_or(FIRST_PORT, |port| port + 2);
                let app = json!({
                    "kind": kind.word(),
                    "source": source,
                    "repository": repository(source),
                    "branch": branch,
                    "port": taken,
                    "database": database,
                    "cache": cache,
                });
                apps.insert(name.clone(), app);
            }
        }
        let text = format!("{}\n", json!({ "apps": apps }));
        let next = file.with_extension("next");
        fs::write(&next, text)
            .and_then(|()| fs::rename(&next, file))
            .map_err(|e| format!("declarations not written: {e}"))?;
        Ok(format!("{self}: recorded, the system is applying it"))
    }
}

fn read(file: &Path) -> Result<Map<String, Value>, String> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("declarations unreadable: {e}")),
    };
    let value: Value =
        serde_json::from_str(&text).map_err(|e| format!("declarations unreadable: {e}"))?;
    Ok(value["apps"].as_object().cloned().unwrap_or_default())
}

/// What is declared, and how the last application of it ended.
pub(crate) fn list(file: &Path) -> Result<String, String> {
    let mut lines: Vec<String> = read(file)?
        .iter()
        .map(|(name, app)| format!("{name} {}", app["kind"].as_str().unwrap_or("unknown")))
        .collect();
    if let Ok(status) = fs::read_to_string(file.with_file_name("status")) {
        lines.push(format!("status={}", status.trim()));
    }
    Ok(lines.join("\n"))
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Remove(name) => write!(f, "remove {name}"),
            Self::Database(name) => write!(f, "create database {name}"),
            Self::Application {
                kind,
                name,
                source,
                branch,
                database,
                cache,
            } => {
                write!(f, "create {} {name} {source} {branch}", kind.word())?;
                if *database {
                    f.write_str(" database")?;
                }
                if *cache {
                    f.write_str(" cache")?;
                }
                Ok(())
            }
        }
    }
}
