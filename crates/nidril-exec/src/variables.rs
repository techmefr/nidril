//! Variables of applications. The value comes sealed for the host: this program
//! passes it on and cannot read it.

use nidril_core::day;
use std::fmt;

/// A public key and a tag around at least nothing, and around the longest value.
const SEALED: std::ops::RangeInclusive<usize> = 108..=2840;
/// The same around the values of an import.
const IMPORTED: std::ops::RangeInclusive<usize> = 108..=5442;
const MOST_NAMES: usize = 64;
const LONGEST_NAMES: usize = 1200;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Variable {
    application: String,
    /// Several, each once and with a comma between them, when they come together.
    name: String,
    what: What,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum What {
    Set(String),
    Import(String),
    Unset,
    /// The last day it is good, and every how many days to replace it.
    Until(String, String),
    /// Refused from now on, until another value comes.
    Revoke,
}

const NEVER: &str = "never";
const MOST_DAYS: u16 = 3650;

fn is_last(text: &str) -> bool {
    text == NEVER || day::read(text).is_some()
}

fn is_delay(text: &str) -> bool {
    let is_right = |days: &u16| (1..=MOST_DAYS).contains(days) && days.to_string() == text;
    text == NEVER || text.parse().ok().as_ref().is_some_and(is_right)
}

/// What the previews of an application are given, and what tells the forge about
/// it, are apart from what it is given. So is where the alerts of the host go.
const APART: [&str; 8] = [
    "@previews",
    "@forge",
    "@alerts",
    "@webhook",
    "@journals",
    "@traces",
    "@events",
    "@assistant",
];

fn owner(text: &str) -> &str {
    APART
        .iter()
        .find_map(|suffix| text.strip_suffix(suffix))
        .unwrap_or(text)
}

fn is_holder(text: &str) -> bool {
    super::is_name(owner(text))
}

pub(crate) fn is_variable(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn are_variables(text: &str) -> bool {
    let names: Vec<&str> = text.split(',').collect();
    let once: std::collections::BTreeSet<&&str> = names.iter().collect();
    text.len() <= LONGEST_NAMES
        && names.len() <= MOST_NAMES
        && once.len() == names.len()
        && names.iter().all(|name| is_variable(name))
}

fn is_sealed(text: &str, lengths: &std::ops::RangeInclusive<usize>) -> bool {
    lengths.contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl Variable {
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        let (application, name, what) = match words {
            ["import", application, names, sealed]
                if is_holder(application)
                    && are_variables(names)
                    && is_sealed(sealed, &IMPORTED) =>
            {
                return Some(Self {
                    application: (*application).into(),
                    name: (*names).into(),
                    what: What::Import((*sealed).into()),
                })
            }
            ["set", application, name, sealed] if is_sealed(sealed, &SEALED) => {
                (application, name, What::Set((*sealed).into()))
            }
            ["unset", application, name] => (application, name, What::Unset),
            // What a preview or the host itself is given is never published.
            ["until", application, name, last, days]
                if super::is_name(application) && is_last(last) && is_delay(days) =>
            {
                let what = What::Until((*last).into(), (*days).into());
                (application, name, what)
            }
            ["revoke", application, name] if super::is_name(application) => {
                (application, name, What::Revoke)
            }
            _ => return None,
        };
        (is_holder(application) && is_variable(name)).then(|| Self {
            application: (*application).into(),
            name: (*name).into(),
            what,
        })
    }

    /// Whose variable it is, for itself, its previews or the forge.
    pub fn application(&self) -> &str {
        owner(&self.application)
    }
}

impl fmt::Display for Variable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            application,
            name,
            what,
        } = self;
        match what {
            What::Import(sealed) => write!(f, "import {application} {name} {sealed}"),
            What::Set(sealed) => write!(f, "set {application} {name} {sealed}"),
            What::Unset => write!(f, "unset {application} {name}"),
            What::Until(last, days) => write!(f, "until {application} {name} {last} {days}"),
            What::Revoke => write!(f, "revoke {application} {name}"),
        }
    }
}
