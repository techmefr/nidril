//! Until when each variable is good, and when it is to be replaced. Only names and
//! days: a value never comes here.

use nidril_core::day;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Told this many days before the end.
const SOON: u64 = 7;
const LONGEST: u64 = 10 * 366;
const MOST_DAYS: u64 = 3650;
const NEVER: &str = "never";

/// Days are counted from 1970, in UTC.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct End {
    /// The last day it is good.
    until: Option<u64>,
    /// Replaced again after this many days: only said, it refuses nothing.
    every: Option<u64>,
    /// When it was replaced, as far as is known.
    since: u64,
    #[serde(default)]
    is_revoked: bool,
}

/// By application, then by name.
pub type Ends = BTreeMap<String, BTreeMap<String, End>>;

fn told(day: Option<u64>) -> String {
    day.map_or(NEVER.into(), day::date)
}

impl End {
    fn state(&self, today: u64) -> &'static str {
        if self.is_revoked {
            return "revoked";
        }
        match self.until {
            Some(until) if until < today => return "ended",
            Some(until) if until - today <= SOON => return "ending",
            _ => {}
        }
        let is_due = self.every.is_some_and(|every| self.since + every <= today);
        if is_due {
            "due"
        } else {
            "good"
        }
    }

    /// For the console and the alerts.
    pub fn line(&self, today: u64) -> String {
        let every = self.every.map_or(NEVER.into(), |days| days.to_string());
        let (until, since) = (told(self.until), day::date(self.since));
        format!("{until} {every} {since} {}", self.state(today))
    }

    /// For who publishes, when it may refuse something.
    pub fn bound(&self) -> Option<String> {
        if self.is_revoked {
            return Some("revoked".into());
        }
        self.until.map(day::date)
    }
}

fn until(text: &str, today: u64) -> Result<Option<u64>, &'static str> {
    if text == NEVER {
        return Ok(None);
    }
    let day = day::read(text).ok_or("not a date")?;
    if day < today {
        return Err("this day is over: revoke the variable to refuse it now");
    }
    if day - today > LONGEST {
        return Err("this date is too far");
    }
    Ok(Some(day))
}

fn every(text: &str) -> Result<Option<u64>, &'static str> {
    if text == NEVER {
        return Ok(None);
    }
    let days = text
        .parse()
        .ok()
        .filter(|days| (1..=MOST_DAYS).contains(days));
    days.map(Some).ok_or("not a number of days")
}

/// A revoked one stays so: only another value changes that.
pub fn limit(
    ends: &mut Ends,
    (app, name): (&str, &str),
    (last, days): (&str, &str),
    today: u64,
) -> Result<(), &'static str> {
    let (until, every) = (until(last, today)?, every(days)?);
    let before = ends.get(app).and_then(|names| names.get(name)).cloned();
    let before = before.unwrap_or(End {
        since: today,
        ..End::default()
    });
    let next = End {
        until,
        every,
        ..before
    };
    let names = ends.entry(app.into()).or_default();
    if next.until.is_none() && next.every.is_none() && !next.is_revoked {
        names.remove(name);
    } else {
        names.insert(name.into(), next);
    }
    Ok(())
}

pub fn revoke(ends: &mut Ends, app: &str, name: &str, today: u64) {
    let names = ends.entry(app.into()).or_default();
    let end = names.entry(name.into()).or_insert(End {
        since: today,
        ..End::default()
    });
    end.is_revoked = true;
}

/// Another value has no end yet. How often to replace it still holds, from today.
pub fn replaced(ends: &mut Ends, app: &str, name: &str, today: u64) {
    let Some(names) = ends.get_mut(app) else {
        return;
    };
    let Some(End {
        every: Some(every), ..
    }) = names.remove(name)
    else {
        return;
    };
    let next = End {
        every: Some(every),
        since: today,
        ..End::default()
    };
    names.insert(name.into(), next);
}
