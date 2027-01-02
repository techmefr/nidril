//! The variables file of an application, edited one name at a time. What was
//! written by hand stays as it is.

use serde::Deserialize;

pub const MAX_VALUE: usize = 2048;

/// Names the host decides, or that change how the application is started.
const RESERVED: [&str; 3] = ["PORT", "HOME", "PATH"];
const RESERVED_STARTS: [&str; 3] = ["COMPOSE_", "DOCKER_", "PODMAN_"];

/// How the program that reads the file takes a value.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// As it is, to the end of the line.
    Raw,
    /// Like a shell: quotes have a meaning.
    Quoted,
}

pub fn is_name(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name) || RESERVED_STARTS.iter().any(|start| name.starts_with(start))
}

struct Entry<'a> {
    name: Option<&'a str>,
    lines: Vec<&'a str>,
}

/// A quoted value may hold several lines: they are not other variables, and
/// their text must never pass for a name.
fn is_open(line: &str) -> Option<char> {
    let value = line.split_once('=')?.1.trim_start();
    let quote = value.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    (!closes(&value[1..], quote)).then_some(quote)
}

fn closes(text: &str, quote: char) -> bool {
    let mut is_escaped = false;
    for c in text.chars() {
        if c == quote && !is_escaped {
            return true;
        }
        is_escaped = c == '\\' && !is_escaped;
    }
    false
}

fn entries(text: &str, style: Style) -> Vec<Entry<'_>> {
    let mut list = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let name = line
            .split_once('=')
            .map(|(name, _)| name.trim())
            .filter(|name| is_name(name));
        let mut entry = Entry {
            name,
            lines: vec![line],
        };
        if let (Style::Quoted, Some(_), Some(quote)) = (style, name, is_open(line)) {
            for next in lines.by_ref() {
                entry.lines.push(next);
                if closes(next, quote) {
                    break;
                }
            }
        }
        list.push(entry);
    }
    list
}

pub fn names(text: &str, style: Style) -> Vec<String> {
    let mut names: Vec<String> = entries(text, style)
        .iter()
        .filter_map(|entry| entry.name.map(String::from))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// What a file says, where a value is taken as it is.
pub fn values(text: &str) -> Vec<(String, String)> {
    entries(text, Style::Raw)
        .iter()
        .filter_map(|entry| {
            let (_, value) = entry.lines[0].split_once('=')?;
            Some((entry.name?.into(), value.into()))
        })
        .collect()
}

/// The value as the application reads it. One that holds on several lines, or
/// that a shell would work out, is left aside.
pub fn read(text: &str, style: Style) -> Vec<(String, String)> {
    entries(text, style)
        .iter()
        .filter(|entry| entry.lines.len() == 1)
        .filter_map(|entry| {
            let (_, value) = entry.lines[0].split_once('=')?;
            let value = match style {
                Style::Raw => value,
                Style::Quoted => unquoted(value.trim())?,
            };
            Some((entry.name?.into(), value.into()))
        })
        .collect()
}

fn unquoted(value: &str) -> Option<&str> {
    for quote in ['\'', '"'] {
        if let Some(inside) = value.strip_prefix(quote) {
            let inside = inside.strip_suffix(quote)?;
            let is_worked_out = quote == '"' && inside.contains(['\\', '$', '`']);
            return (!inside.contains(quote) && !is_worked_out).then_some(inside);
        }
    }
    (!value.contains(['\'', '"', '\\'])).then_some(value)
}

fn is_plain(value: &str) -> bool {
    value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._-/:@%+=,".contains(&b))
}

fn written(value: &str, style: Style) -> Result<String, &'static str> {
    if value.len() > MAX_VALUE {
        return Err("the value is too long");
    }
    if value.chars().any(char::is_control) {
        return Err("a value holds on one line");
    }
    if value.trim() != value {
        return Err("a value does not start or end with a space");
    }
    if style == Style::Raw || is_plain(value) {
        return Ok(value.into());
    }
    if value.contains('\'') || value.ends_with('\\') {
        return Err(
            "this application takes no value with a single quote, or ending with a backslash",
        );
    }
    Ok(format!("'{value}'"))
}

/// The file with this variable set, or without it.
pub fn with(
    text: &str,
    style: Style,
    name: &str,
    value: Option<&str>,
) -> Result<String, &'static str> {
    if !is_name(name) || is_reserved(name) {
        return Err("this name is not accepted");
    }
    let mut line = match value {
        Some(value) => Some(format!("{name}={}", written(value, style)?)),
        None => None,
    };
    let list = entries(text, style);
    let is_known = list.iter().any(|entry| entry.name == Some(name));
    if value.is_none() && !is_known {
        return Err("this variable is not set");
    }
    let mut kept: Vec<String> = Vec::new();
    for entry in list {
        if entry.name == Some(name) {
            kept.extend(line.take());
        } else {
            kept.extend(entry.lines.into_iter().map(String::from));
        }
    }
    kept.extend(line);
    Ok(kept.iter().map(|line| format!("{line}\n")).collect())
}
