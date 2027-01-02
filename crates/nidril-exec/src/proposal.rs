//! What a repository asks for itself, in `nidril.json`. Nothing of it is run: it
//! becomes changes the console could have asked one by one, shown before any is made.

use crate::{declare::Change, Action};
use serde::Deserialize;
use std::collections::BTreeMap;

pub const FILE: &str = "nidril.json";
pub const MOST_BYTES: u64 = 16 * 1024;
const VERSION: u32 = 1;
const MOST_TEXT: usize = 120;
const MOST_VARIABLES: usize = 30;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Site,
    Node,
    Dockerfile,
    Compose,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Base {
    Postgresql,
    Mariadb,
}

/// Whoever writes one cannot ask for more than what is here: any other word is
/// refused by its name.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    version: u32,
    #[serde(default)]
    about: String,
    kind: Kind,
    port: Option<u16>,
    entry: Option<String>,
    data: Option<String>,
    database: Option<Base>,
    #[serde(default)]
    cache: bool,
    #[serde(default)]
    build: BTreeMap<String, String>,
    before: Option<String>,
    after: Option<String>,
    #[serde(default)]
    tasks: BTreeMap<String, String>,
    sleep: Option<u16>,
    #[serde(default)]
    variables: BTreeMap<String, String>,
}

fn sentence(text: &str) -> String {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .collect();
    let words: Vec<&str> = words.into_iter().filter(|word| !word.is_empty()).collect();
    words.join(" ").chars().take(MOST_TEXT).collect()
}

fn is_variable(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// The changes this recipe asks for, for an application of this name.
fn changes(recipe: &Recipe, name: &str, source: &str, branch: &str) -> Result<Vec<String>, String> {
    let port = || recipe.port.ok_or("`port` is missing");
    let unwanted = |is_given: bool, word: &str| match is_given {
        true => Err(format!("`{word}` is not for this kind of application")),
        false => Ok(()),
    };
    let is_node = matches!(recipe.kind, Kind::Node);
    let is_image = matches!(recipe.kind, Kind::Dockerfile);
    unwanted(recipe.cache && !is_node, "cache")?;
    unwanted(recipe.data.is_some() && !is_image, "data")?;
    unwanted(
        recipe.entry.is_some() && !matches!(recipe.kind, Kind::Compose),
        "entry",
    )?;
    unwanted(recipe.database.is_some() && !is_node, "database")?;
    unwanted(
        recipe.port.is_some() && matches!(recipe.kind, Kind::Site | Kind::Node),
        "port",
    )?;
    let mut asked = vec![match recipe.kind {
        Kind::Site => format!("create site {name} {source} {branch}"),
        Kind::Node => {
            let cache = if recipe.cache { " cache" } else { "" };
            let database = match recipe.database {
                Some(Base::Postgresql) => " database",
                _ => "",
            };
            format!("create node {name} {source} {branch}{database}{cache}")
        }
        Kind::Dockerfile => {
            let data = recipe.data.as_ref().map(|data| format!(" {data}"));
            let data = data.unwrap_or_default();
            format!(
                "create dockerfile {name} {source} {branch} {}{data}",
                port()?
            )
        }
        Kind::Compose => {
            let entry = recipe.entry.as_ref().ok_or("`entry` is missing")?;
            format!(
                "create compose {name} {source} {branch} {entry} {}",
                port()?
            )
        }
    }];
    if matches!(recipe.database, Some(Base::Mariadb)) {
        asked.push(format!("create database {name}-db mariadb"));
        asked.push(format!("attach {name} {name}-db"));
    }
    if !recipe.build.is_empty() {
        let settings = recipe
            .build
            .iter()
            .map(|(key, value)| format!("{key}={value}"));
        let settings: Vec<String> = settings.collect();
        asked.push(format!("recipe {name} {}", settings.join(" ")));
    }
    asked.extend(
        recipe
            .before
            .iter()
            .map(|script| format!("before {name} {script}")),
    );
    asked.extend(
        recipe
            .after
            .iter()
            .map(|script| format!("after {name} {script}")),
    );
    let tasks = recipe.tasks.iter();
    asked.extend(tasks.map(|(script, pace)| format!("schedule {name} {script} {pace}")));
    asked.extend(
        recipe
            .sleep
            .iter()
            .map(|minutes| format!("sleep {name} {minutes}")),
    );
    Ok(asked)
}

/// The one action that does all of it, if each change is one this host accepts.
pub(crate) fn together(file: &str, name: &str, asked: &[String]) -> Result<String, String> {
    for one in asked {
        let words: Vec<&str> = one.split(' ').collect();
        if Change::parse(&words).is_none() {
            return Err(format!("{file} is refused: `{}`", sentence(one)));
        }
    }
    let action = format!("together {name} + {}", asked.join(" + "));
    if action.parse::<Action>().is_err() {
        return Err(format!("{file} asks for more than one application takes"));
    }
    Ok(action)
}

/// What to show, and the one action that does it all.
///
/// # Errors
/// When the recipe asks for something that does not exist, which is named.
pub fn read(text: &str, name: &str, source: &str, branch: &str) -> Result<String, String> {
    let recipe: Recipe =
        serde_json::from_str(text).map_err(|e| format!("{FILE} is refused: {e}"))?;
    if recipe.version != VERSION {
        return Err(format!("{FILE} is of a version this host does not know"));
    }
    if recipe.variables.len() > MOST_VARIABLES {
        return Err(format!("{FILE} asks for too many variables"));
    }
    if let Some(name) = recipe.variables.keys().find(|name| !is_variable(name)) {
        return Err(format!(
            "{FILE} is refused: `{}` is no variable",
            sentence(name)
        ));
    }
    let asked =
        changes(&recipe, name, source, branch).map_err(|e| format!("{FILE} is refused: {e}"))?;
    let action = together(FILE, name, &asked)?;
    let mut lines = vec![format!("about={}", sentence(&recipe.about))];
    let needs = recipe.variables.iter();
    lines.extend(needs.map(|(name, text)| format!("needs={name} {}", sentence(text))));
    lines.push(format!("action={action}"));
    Ok(lines.join("\n"))
}
