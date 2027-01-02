//! The configuration of an application, said again as the orders that would make
//! another one like it. Nothing is changed here, and no secret, data, address nor
//! key of the first one is in what is said: what stays behind is named.

use crate::{
    declare::{self, CREATED_TOGETHER, PUSHED, SSH},
    proposal::together,
};
use serde_json::{Map, Value};
use std::path::Path;

/// Orders of this length at most: the rest follows in others.
const MOST_WORDS: usize = 4000;
const IMAGE: &str = "image";

/// What stays with the first one, by the keys it is declared with.
const LEFT: [(&str, &[&str]); 6] = [
    ("address", &["domain", "redirects", "admitted"]),
    ("hooks", &["hooks"]),
    ("groups", &["groups"]),
    (
        "lent",
        &[
            "borrowed", "reaches", "serves", "mounted", "shares", "paths",
        ],
    ),
    ("keys", &["keys"]),
    (
        "rest",
        &[
            "labels",
            "measured",
            "audience",
            "indicators",
            "follow",
            "protected",
            "maintenance",
        ],
    ),
];

/// `orders=` are sent one after the other; `without=` tells what none of them does.
pub(crate) fn plan(file: &Path, name: &str, to: &str) -> Result<String, String> {
    let apps = declare::read(file)?;
    let app = apps
        .get(name)
        .filter(|app| app["port"].is_u64())
        .ok_or("no application declared under this name")?;
    let asked = orders(&apps, app, to).ok_or("this application is not declared plainly")?;
    // It stands between two orders, and would end one in the middle of a value.
    if asked.iter().any(|one| one.contains(" + ")) {
        return Err("one of its settings holds a `+` alone, and is not said in an order".into());
    }
    let mut lines: Vec<String> = without(app)
        .into_iter()
        .map(|one| format!("without={one}"))
        .collect();
    for some in parts(&asked) {
        lines.push(format!("action={}", together(name, to, some)?));
    }
    Ok(lines.join("\n"))
}

/// What makes it, then who it is closed to, then the rest.
fn orders(apps: &Map<String, Value>, app: &Value, to: &str) -> Option<Vec<String>> {
    let mut asked = vec![created(app, to)?];
    asked.extend(based(apps, app, to));
    let is = |key: &str| app[key] == true;
    asked.extend(is("unrouted").then(|| format!("unroute {to}")));
    if is("signin") {
        let groups = words(&app["among"]).join(",");
        let only = if groups.is_empty() { "" } else { " for " };
        asked.push(format!("join {to}{only}{groups}"));
    }
    asked.extend(is("vouched").then(|| format!("vouch {to} on")));
    asked.extend(
        words(&app["refused"])
            .iter()
            .map(|one| format!("refuse {to} {one}")),
    );
    let number = |value: &Value| value.as_u64().map(|one| one.to_string());
    asked.extend(number(&app["limit"]).map(|rate| format!("limit {to} {rate}")));
    asked.extend(both(&app["proxy"], "body", "seconds").map(|one| format!("proxy {to} {one}")));
    if let Some(recipe) = app["recipe"].as_object().filter(|one| !one.is_empty()) {
        let given = pairs(recipe).map(|(key, value)| format!("{key}={value}"));
        let given: Vec<String> = given.collect();
        asked.push(format!("recipe {to} {}", given.join(" ")));
    }
    for when in ["before", "after"] {
        asked.extend(app[when].as_str().map(|one| format!("{when} {to} {one}")));
    }
    asked.extend(
        each(app, "schedules").map(|(script, pace)| format!("schedule {to} {script} {pace}")),
    );
    asked.extend(
        words(&app["suspended"])
            .iter()
            .map(|one| format!("suspend {to} {one}")),
    );
    asked.extend(number(&app["sleep"]["minutes"]).map(|one| format!("sleep {to} {one}")));
    asked.extend(each(app, "headers").map(|(key, value)| format!("header {to} {key} {value}")));
    for (from, one) in app["moved"].as_object().into_iter().flatten() {
        let word = if one["permanent"] == true {
            "permanent"
        } else {
            "temporary"
        };
        asked.push(format!(
            "forward {to} {from} {} {word}",
            one["to"].as_str()?
        ));
    }
    for (path, seconds) in app["cached"].as_object().into_iter().flatten() {
        asked.push(format!("cache {to} {path} {seconds}"));
    }
    asked.extend(
        app["previews"]
            .is_u64()
            .then(|| format!("previews {to} on")),
    );
    if let Some(steps) = app["stages"]["steps"].as_array() {
        let steps: Vec<String> = steps.iter().map(Value::to_string).collect();
        let pace = number(&app["stages"]["minutes"]).unwrap_or(declare::BY_HAND.into());
        asked.push(format!("stages {to} {} {pace}", steps.join(",")));
    }
    asked.extend(number(&app["pages"]["minutes"]).map(|one| format!("pages {to} {one}")));
    if let Some(seconds) = number(&app["copies"]["seconds"]) {
        let paths = words(&app["copies"]["paths"]).join(" ");
        asked.push(format!("copies {to} {seconds} {paths}"));
    }
    if app["images"].is_object() {
        let all = |key: &str| words(&app["images"][key]);
        let (widths, qualities) = (all("widths").join(","), all("qualities").join(","));
        let origins = all("origins").join(" ");
        let asks = format!("images {to} {widths} {qualities} {origins}");
        asked.push(asks.trim_end().into());
    }
    asked.extend(
        app["scraped"]
            .as_str()
            .map(|one| format!("scrape {to} {one}")),
    );
    asked.extend(each(app, "rules").map(|(label, rule)| format!("rule {to} {label} {rule}")));
    Some(asked)
}

fn created(app: &Value, to: &str) -> Option<String> {
    let kind = app["kind"].as_str()?;
    let data = app["data"].as_str().map(|one| format!(" {one}"));
    let data = data.unwrap_or_default();
    if kind == IMAGE {
        let memory = app["memory"].as_u64().map(|one| format!(" memory={one}"));
        let memory = memory.unwrap_or_default();
        let (image, inner) = (app["image"].as_str()?, app["inner"].as_u64()?);
        return Some(format!("create image {to} {image} {inner}{data}{memory}"));
    }
    let (source, branch) = (app["source"].as_str()?, app["branch"].as_str()?);
    let start = format!("create {kind} {to} {source} {branch}");
    match kind {
        "site" => Some(start),
        "node" => {
            let has = |key: &str| {
                if app[key] == true {
                    format!(" {key}")
                } else {
                    String::new()
                }
            };
            Some(format!("{start}{}{}", has("database"), has("cache")))
        }
        "dockerfile" => Some(format!("{start} {}{data}", app["inner"].as_u64()?)),
        "compose" => {
            let (entry, inner) = (app["entry"].as_str()?, app["inner"].as_u64()?);
            Some(format!("{start} {entry} {inner}"))
        }
        _ => None,
    }
}

/// A database of its own, empty, in place of the one it was given.
fn based(apps: &Map<String, Value>, app: &Value, to: &str) -> Vec<String> {
    let Some(base) = app["attached"].as_str() else {
        return Vec::new();
    };
    let tool = apps.get(base).and_then(|base| base["tool"].as_str());
    let tool = tool.map(|tool| format!(" {tool}")).unwrap_or_default();
    vec![
        format!("create database {to}-db{tool}"),
        format!("attach {to} {to}-db"),
    ]
}

fn without(app: &Value) -> Vec<&'static str> {
    let is_left = |keys: &[&str]| keys.iter().any(|key| declare::is_held(&app[*key]));
    let source = app["source"].as_str().unwrap_or_default();
    let is_read = source.starts_with(SSH) || source == PUSHED;
    let bases = ["database", "attached", "data"];
    let has_data = is_left(&bases) || app["kind"] == "compose";
    LEFT.iter()
        .filter(|(word, keys)| is_left(keys) || (*word == "keys" && is_read))
        .map(|(word, _)| *word)
        .chain(has_data.then_some("data"))
        .collect()
}

fn parts(asked: &[String]) -> Vec<&[String]> {
    let mut parts = Vec::new();
    let (mut from, mut length) = (0, 0);
    for (at, one) in asked.iter().enumerate() {
        if at - from == CREATED_TOGETHER || (at > from && length + one.len() > MOST_WORDS) {
            parts.push(&asked[from..at]);
            (from, length) = (at, 0);
        }
        length += one.len();
    }
    parts.push(&asked[from..]);
    parts
}

fn words(list: &Value) -> Vec<String> {
    let all = list.as_array().into_iter().flatten();
    all.map(|one| one.as_str().map_or(one.to_string(), String::from))
        .collect()
}

fn pairs(all: &Map<String, Value>) -> impl Iterator<Item = (&String, &str)> {
    all.iter()
        .filter_map(|(key, value)| Some((key, value.as_str()?)))
}

fn each<'a>(app: &'a Value, key: &str) -> impl Iterator<Item = (&'a String, &'a str)> {
    app[key].as_object().into_iter().flat_map(pairs)
}

fn both(value: &Value, one: &str, other: &str) -> Option<String> {
    Some(format!(
        "{} {}",
        value[one].as_u64()?,
        value[other].as_u64()?
    ))
}
