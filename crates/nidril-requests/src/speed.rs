//! How fast the pages of each application showed, as the browsers of its visitors
//! measured it: a date, an application and three numbers. Never an address, a page
//! or a visitor.

use crate::{reached, replace, step, value, Place};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

const DAY: u64 = 86_400;
const DAYS: u64 = 7;
const AHEAD: u64 = 300;
/// Three visits in four go at least this fast.
const USUAL: f64 = 0.75;
/// Main content shown, answer to a gesture, and how much the page moved.
const KINDS: usize = 3;
const UNKNOWN: &str = "-";
/// Nothing at all comes before the first step: most pages do not move.
const STILL: u16 = 0;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Seen {
    visits: u64,
    /// For each kind, how many visits reached each step.
    steps: [BTreeMap<u16, u64>; KINDS],
}

impl Seen {
    fn take(&mut self, values: [Option<u32>; KINDS]) {
        self.visits += 1;
        for (steps, value) in self.steps.iter_mut().zip(values) {
            let step = match value {
                None => continue,
                Some(0) => STILL,
                Some(value) => step(value.into()) + 1,
            };
            *steps.entry(step).or_default() += 1;
        }
    }

    fn add(&mut self, other: &Self) {
        self.visits += other.visits;
        for (mine, theirs) in self.steps.iter_mut().zip(&other.steps) {
            for (step, count) in theirs {
                *mine.entry(*step).or_default() += count;
            }
        }
    }

    fn usual(&self, kind: usize) -> String {
        match reached(&self.steps[kind], USUAL) {
            None => UNKNOWN.into(),
            Some(STILL) => "0".into(),
            Some(step) => value(step - 1).to_string(),
        }
    }
}

struct Visit<'a> {
    at: u64,
    application: &'a str,
    values: [Option<u32>; KINDS],
}

fn visit(text: &str) -> Option<Visit<'_>> {
    let words: Vec<&str> = text.split(' ').collect();
    let [at, application, main, gesture, moved] = words.as_slice() else {
        return None;
    };
    let values = [main, gesture, moved].map(|word| word.parse().ok());
    values.iter().any(Option::is_some).then_some(Visit {
        at: at.split('.').next()?.parse().ok()?,
        application,
        values,
    })
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Speeds {
    #[serde(flatten)]
    place: Place,
    #[serde(default)]
    days: BTreeMap<String, BTreeMap<u64, Seen>>,
}

impl Speeds {
    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    pub fn read(&mut self, journal: &Path, names: &[&str], now: u64) -> io::Result<()> {
        let oldest = first(now) * DAY;
        self.days.retain(|name, _| names.contains(&name.as_str()));
        for name in names {
            let days = self.days.entry((*name).into()).or_default();
            days.retain(|day, _| *day >= first(now));
        }
        let days = &mut self.days;
        self.place.read(journal, |text| {
            let Some(visit) = visit(text).filter(|one| (oldest..=now + AHEAD).contains(&one.at))
            else {
                return;
            };
            if let Some(days) = days.get_mut(visit.application) {
                days.entry(visit.at / DAY).or_default().take(visit.values);
            }
        })
    }

    /// For each application: its visits measured over the week and what three in four
    /// had, then the main content day by day up to this one.
    pub fn report(&self, now: u64) -> String {
        let mut lines = vec![format!("at={now}")];
        for (name, days) in &self.days {
            let mut week = Seen::default();
            days.values().for_each(|one| week.add(one));
            let [main, gesture, moved] = [0, 1, 2].map(|kind| week.usual(kind));
            lines.push(format!(
                "week {name} {} {main} {gesture} {moved}",
                week.visits
            ));
            let each: Vec<String> = (first(now)..first(now) + DAYS)
                .map(|day| days.get(&day).map_or(UNKNOWN.into(), |one| one.usual(0)))
                .collect();
            lines.push(format!("days {name} {}", each.join(",")));
        }
        lines.join("\n") + "\n"
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        replace(path, &serde_json::to_vec(self)?)
    }
}

fn first(now: u64) -> u64 {
    (now / DAY + 1).saturating_sub(DAYS)
}
