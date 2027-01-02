//! Keeping quiet about an application, or the whole host: for a few hours, or at the
//! same hours of each week. What is wrong is still seen and noted, it is not told.

use crate::is_name;
use std::fmt;

const MOST_HOURS: u32 = 168;
const LONGEST_REASON: usize = 80;
const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Silence {
    For {
        name: String,
        hours: u32,
        reason: String,
    },
    Each {
        name: String,
        days: String,
        hours: String,
        zone: String,
        reason: String,
    },
    End(String),
}

fn reason_of(words: &[&str]) -> Option<String> {
    let reason = words.join(" ");
    let is_plain = reason
        .chars()
        .all(|c| c.is_alphanumeric() || " -_.,'()/:".contains(c));
    (!reason.trim().is_empty() && reason.len() <= LONGEST_REASON && is_plain).then_some(reason)
}

fn hours_of(text: &str) -> Option<u32> {
    let hours = text.strip_suffix('h')?;
    let is_plain = !hours.starts_with('0') && hours.bytes().all(|b| b.is_ascii_digit());
    let hours = hours.parse().ok().filter(|_| is_plain)?;
    (1..=MOST_HOURS).contains(&hours).then_some(hours)
}

/// Each day once, in the order of the week.
fn is_days(text: &str) -> bool {
    let places: Option<Vec<usize>> = text
        .split(',')
        .map(|day| DAYS.iter().position(|one| *one == day))
        .collect();
    places.is_some_and(|places| places.is_sorted_by(|a, b| a < b))
}

fn is_clock(text: &str) -> bool {
    let is_under = |part: &str, most: u32| {
        part.len() == 2
            && part.bytes().all(|b| b.is_ascii_digit())
            && part.parse::<u32>().is_ok_and(|number| number < most)
    };
    text.split_once(':')
        .is_some_and(|(hour, minute)| is_under(hour, 24) && is_under(minute, 60))
}

/// From one time to another, the next day when it comes before.
fn is_span(text: &str) -> bool {
    text.split_once('-')
        .is_some_and(|(from, to)| from != to && is_clock(from) && is_clock(to))
}

/// A name of the time zone database, which the host looks for in its own.
fn is_zone(text: &str) -> bool {
    text.len() <= 40
        && text.split('/').all(|part| {
            part.starts_with(|c: char| c.is_ascii_uppercase())
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_+-".contains(&b))
        })
}

impl Silence {
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["unsilence", name] if is_name(name) => Some(Self::End((*name).into())),
            ["silence", name, days, hours, zone, reason @ ..]
                if is_name(name) && is_days(days) && is_span(hours) && is_zone(zone) =>
            {
                Some(Self::Each {
                    name: (*name).into(),
                    days: (*days).into(),
                    hours: (*hours).into(),
                    zone: (*zone).into(),
                    reason: reason_of(reason)?,
                })
            }
            ["silence", name, hours, reason @ ..] if is_name(name) => Some(Self::For {
                name: (*name).into(),
                hours: hours_of(hours)?,
                reason: reason_of(reason)?,
            }),
            _ => None,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::For { name, .. } | Self::Each { name, .. } | Self::End(name) => name,
        }
    }
}

impl fmt::Display for Silence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::For {
                name,
                hours,
                reason,
            } => write!(f, "silence {name} {hours}h {reason}"),
            Self::Each {
                name,
                days,
                hours,
                zone,
                reason,
            } => write!(f, "silence {name} {days} {hours} {zone} {reason}"),
            Self::End(name) => write!(f, "unsilence {name}"),
        }
    }
}
