//! What others write down as they go, read to know what ended.

use crate::{Book, Config, Event, Receiver};
use serde_json::json;
use std::{collections::BTreeSet, fs, path::Path};

const LONGEST_WORD: usize = 60;
const MOST_LINES: usize = 500;

pub fn word(text: &str) -> String {
    let word: String = text
        .chars()
        .take(LONGEST_WORD)
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._:/@+-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if word.is_empty() {
        "-".into()
    } else {
        word
    }
}

/// `None` when it cannot be read: what is unknown is not over.
fn lines(path: &Path) -> Option<Vec<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Some(text.lines().take(MOST_LINES).map(String::from).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
        Err(_) => None,
    }
}

fn first_word(line: &str) -> &str {
    line.split(' ').next().unwrap_or_default()
}

/// `<id> <state> <place> <commit> <asked> <started> <ended>`, once ended.
fn publication(name: &str, line: &str) -> Option<Event> {
    let words: Vec<&str> = line.split(' ').collect();
    let [id, state, place, commit, _, started, ended] = words[..] else {
        return None;
    };
    let kind = match state {
        "succeeded" => "publication.succeeded",
        "failed" => "publication.failed",
        _ => return None,
    };
    let at = ended.parse().ok()?;
    let seconds = started
        .parse()
        .ok()
        .map(|started: u64| u64::saturating_sub(at, started));
    Some(Event {
        kind,
        subject: name.into(),
        at,
        data: json!({
            "build": id, "environment": if place == "live" { "production" } else { "preview" },
            "preview": (place != "live").then_some(place),
            "commit": (commit != "-").then_some(commit), "seconds": seconds,
        }),
    })
}

/// `run <name> <start> <seconds> <end> <why> <values>`. The values stay here.
fn script(line: &str) -> Option<Event> {
    let words: Vec<&str> = line.split(' ').collect();
    let ["run", name, start, seconds, end, why, _] = words[..] else {
        return None;
    };
    let kind = match end {
        "ok" => "script.succeeded",
        "failed" | "timeout" => "script.failed",
        _ => return None,
    };
    let (start, seconds): (u64, u64) = (start.parse().ok()?, seconds.parse().ok()?);
    Some(Event {
        kind,
        subject: name.into(),
        at: start + seconds,
        data: json!({ "end": end, "reason": why, "seconds": seconds }),
    })
}

/// Look at every source, and write down what is to be told.
pub fn look(book: &mut Book, config: &Config, receivers: &[Receiver], now: u64) {
    let mut events = Vec::new();
    for (name, path) in &config.publications {
        let Some(lines) = lines(path) else { continue };
        let ended: BTreeSet<String> = lines
            .into_iter()
            .filter(|line| publication(name, line).is_some())
            .collect();
        let (new, _) = book.fresh(&format!("publication {name}"), ended, first_word);
        events.extend(new.iter().filter_map(|line| publication(name, line)));
    }
    if let Some(lines) = lines(&config.scripts) {
        let (new, _) = book.fresh("scripts", lines.into_iter().collect(), |line| line);
        events.extend(new.iter().filter_map(|line| script(line)));
    }
    if let Some(problems) = lines(&config.alerts) {
        let (new, over) = book.fresh("alerts", problems.into_iter().collect(), first_word);
        for (kind, all) in [("alert.opened", new), ("alert.over", over)] {
            // `<name> <text>`: the text may change while the problem stays.
            events.extend(all.into_iter().map(|line| Event {
                kind,
                subject: config.host.clone(),
                at: now,
                data: json!({ "text": line.split_once(' ').map_or("", |(_, text)| text) }),
            }));
        }
    }
    events.sort_by_key(|event| event.at);
    for event in &events {
        book.tell(&config.host, event, receivers, now);
    }
}
