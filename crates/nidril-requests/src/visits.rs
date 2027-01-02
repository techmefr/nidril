//! Which pages of an application are seen, and from where their visitors came: a
//! date, an application, the path of a page and the name of another site. Never an
//! address nor a visitor, and nothing that would link two visits.

use crate::{replace, Place};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

const DAY: u64 = 86_400;
const DAYS: u64 = 7;
const AHEAD: u64 = 300;
const UNKNOWN: &str = "-";
/// What anyone can send is bounded: beyond, only the total grows.
const MOST_NAMES: usize = 500;
const SHOWN_PAGES: usize = 15;
const SHOWN_SOURCES: usize = 10;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Seen {
    views: u64,
    pages: BTreeMap<String, u64>,
    sources: BTreeMap<String, u64>,
}

fn count(names: &mut BTreeMap<String, u64>, name: &str) {
    if name == UNKNOWN {
        return;
    }
    if let Some(count) = names.get_mut(name) {
        *count += 1;
    } else if names.len() < MOST_NAMES {
        names.insert(name.into(), 1);
    }
}

fn most<'a>(each: impl Iterator<Item = &'a BTreeMap<String, u64>>) -> Vec<(&'a str, u64)> {
    let mut sum: BTreeMap<&str, u64> = BTreeMap::new();
    for (name, count) in each.flatten() {
        *sum.entry(name).or_default() += count;
    }
    let mut sum: Vec<_> = sum.into_iter().collect();
    sum.sort_by(|(one, few), (other, many)| many.cmp(few).then(one.cmp(other)));
    sum
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Visits {
    #[serde(flatten)]
    place: Place,
    #[serde(default)]
    days: BTreeMap<String, BTreeMap<u64, Seen>>,
}

impl Visits {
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
            let words: Vec<&str> = text.split(' ').collect();
            let [at, application, page, source] = words.as_slice() else {
                return;
            };
            let at = at.split('.').next().and_then(|at| at.parse().ok());
            let Some(at) = at.filter(|at| (oldest..=now + AHEAD).contains(at)) else {
                return;
            };
            if let Some(days) = days.get_mut(*application).filter(|_| *page != UNKNOWN) {
                let seen: &mut Seen = days.entry(at / DAY).or_default();
                seen.views += 1;
                count(&mut seen.pages, page);
                count(&mut seen.sources, source);
            }
        })
    }

    /// The pages seen of one application over the week, then day by day up to this
    /// one, its most seen pages and the sites that lead there most.
    pub fn report(&self, name: &str, now: u64) -> String {
        let none = BTreeMap::new();
        let days = self.days.get(name).unwrap_or(&none);
        let views = |day| days.get(&day).map_or(0, |one: &Seen| one.views);
        let each: Vec<u64> = (first(now)..first(now) + DAYS).map(views).collect();
        let total: u64 = each.iter().sum();
        let each: Vec<String> = each.iter().map(u64::to_string).collect();
        let mut lines = vec![
            format!("at={now}"),
            format!("views {total} {}", each.join(",")),
        ];
        let pages = most(days.values().map(|one| &one.pages));
        let pages = pages.into_iter().take(SHOWN_PAGES);
        lines.extend(pages.map(|(page, count)| format!("page {count} {page}")));
        let sources = most(days.values().map(|one| &one.sources));
        let sources = sources.into_iter().take(SHOWN_SOURCES);
        lines.extend(sources.map(|(source, count)| format!("from {count} {source}")));
        lines.join("\n") + "\n"
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        replace(path, &serde_json::to_vec(self)?)
    }
}

fn first(now: u64) -> u64 {
    (now / DAY + 1).saturating_sub(DAYS)
}
