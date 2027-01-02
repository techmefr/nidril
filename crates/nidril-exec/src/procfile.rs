//! The processes of a `Procfile`, said with what this host knows: a script of
//! package.json for each. What cannot be said that way is told by its line.

use crate::{
    declare::{is_command, is_script},
    proposal::together,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub const FILE: &str = "Procfile";
/// Between the Procfile and package.json, on the standard input.
pub const BETWEEN: char = '\0';
const CRON_FIELDS: usize = 5;
const USUAL_START: &str = "start";
const PACES: [(&str, &str); 7] = [
    ("*/5 * * * *", "5min"),
    ("*/15 * * * *", "15min"),
    ("*/30 * * * *", "30min"),
    ("0 * * * *", "hourly"),
    ("0 0 * * *", "daily"),
    ("0 0 * * 1", "weekly"),
    ("0 0 1 * *", "monthly"),
];

#[derive(Deserialize)]
struct Package {
    #[serde(default)]
    scripts: BTreeMap<String, String>,
}

/// Why a line is left aside.
#[derive(Clone, Copy)]
enum Left {
    Line,
    Type,
    Script,
    Pace,
    Twice,
}

impl Left {
    fn word(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Type => "type",
            Self::Script => "script",
            Self::Pace => "pace",
            Self::Twice => "twice",
        }
    }
}

impl Package {
    /// The script this command runs, by its name or by what it holds.
    fn script(&self, command: &str) -> Option<&str> {
        let words: Vec<&str> = command.split_whitespace().collect();
        let named = match words[..] {
            ["npm", "start"] => Some(USUAL_START),
            ["npm" | "pnpm" | "yarn", "run", name] | ["pnpm" | "yarn", name] => Some(name),
            _ => None,
        };
        let held = || {
            let same = |text: &str| text.split_whitespace().eq(words.iter().copied());
            self.scripts.iter().find(|(_, text)| same(text))
        };
        match named {
            Some(name) => self.scripts.get_key_value(name),
            None => held(),
        }
        .map(|(name, _)| name.as_str())
    }
}

/// The pace of a cron line, and its command.
fn paced(text: &str) -> Option<(&'static str, String)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let (times, command) = words.split_at_checked(CRON_FIELDS)?;
    let times = times.join(" ");
    let (_, pace) = PACES.iter().find(|(known, _)| *known == times)?;
    (!command.is_empty()).then(|| (*pace, command.join(" ")))
}

#[derive(Default)]
struct Read {
    start: Option<String>,
    before: Option<String>,
    tasks: BTreeMap<String, &'static str>,
}

impl Read {
    fn take(&mut self, line: &str, package: &Package) -> Result<(), Left> {
        let (kind, command) = line.split_once(':').ok_or(Left::Line)?;
        let script = |command: &str| package.script(command).ok_or(Left::Script);
        let task = |command: &str| {
            script(command).and_then(|name| match is_script(name) {
                true => Ok(name.to_string()),
                false => Err(Left::Script),
            })
        };
        match kind.trim() {
            "web" => {
                let name = script(command)?;
                if !is_command(name) {
                    return Err(Left::Script);
                }
                once(&mut self.start, name.into())
            }
            "release" => once(&mut self.before, task(command)?),
            "worker" => self.plan(task(command)?, "always"),
            "cron" => {
                let (pace, command) = paced(command).ok_or(Left::Pace)?;
                self.plan(task(&command)?, pace)
            }
            _ => Err(Left::Type),
        }
    }

    fn plan(&mut self, script: String, pace: &'static str) -> Result<(), Left> {
        if self.tasks.contains_key(&script) {
            return Err(Left::Twice);
        }
        self.tasks.insert(script, pace);
        Ok(())
    }
}

fn once(place: &mut Option<String>, name: String) -> Result<(), Left> {
    if place.is_some() {
        return Err(Left::Twice);
    }
    *place = Some(name);
    Ok(())
}

/// What to show, and the one action that does it all.
///
/// # Errors
/// When there is no package.json that can be read, or no process that answers.
pub fn read(text: &str, name: &str, source: &str, branch: &str) -> Result<String, String> {
    let (processes, package) = text
        .split_once(BETWEEN)
        .ok_or("a Procfile is only read beside a package.json")?;
    let package: Package =
        serde_json::from_str(package).map_err(|_| "package.json cannot be read".to_string())?;
    let mut read = Read::default();
    let mut left = Vec::new();
    let mut kinds = BTreeSet::new();
    for (at, line) in processes.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        kinds.extend(line.split_once(':').map(|(kind, _)| kind.trim()));
        if let Err(why) = read.take(line, &package) {
            left.push(format!("left={} {}", at + 1, why.word()));
        }
    }
    if !kinds.contains("web") {
        return Err("this Procfile has no web process: nothing would answer".into());
    }
    let mut asked = vec![format!("create node {name} {source} {branch}")];
    let start = read.start.filter(|start| start != USUAL_START);
    asked.extend(start.map(|start| format!("recipe {name} start={start}")));
    asked.extend(read.before.map(|script| format!("before {name} {script}")));
    let tasks = read.tasks.iter();
    asked.extend(tasks.map(|(script, pace)| format!("schedule {name} {script} {pace}")));
    let action = together(FILE, name, &asked)?;
    let mut lines = vec![format!("about={FILE}")];
    lines.append(&mut left);
    lines.push(format!("action={action}"));
    Ok(lines.join("\n"))
}
