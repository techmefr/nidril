//! Scripts written in the configuration of the host. From here one only names
//! them, and gives the values they ask for.

use std::fmt;

const MOST_VALUES: usize = 12;
const LONGEST_VALUE: usize = 128;
const LONGEST_KEY: usize = 32;
const LONGEST_NAME: usize = 41;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Script {
    Run {
        name: String,
        values: Vec<String>,
    },
    Stop(String),
    /// Leave its calendar aside: it only runs when asked.
    Suspend(String),
    Resume(String),
}

fn is_script(name: &str) -> bool {
    name.len() <= LONGEST_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `key=value`, made of characters that mean nothing to a shell.
fn is_value(text: &str) -> bool {
    let Some((key, value)) = text.split_once('=') else {
        return false;
    };
    key.len() <= LONGEST_KEY
        && key.starts_with(|c: char| c.is_ascii_lowercase())
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && (1..=LONGEST_VALUE).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:/@+,=-".contains(&b))
}

impl Script {
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        let [verb, name, values @ ..] = words else {
            return None;
        };
        if !is_script(name) {
            return None;
        }
        let name = (*name).to_string();
        match (*verb, values) {
            ("run", _) if values.len() <= MOST_VALUES && values.iter().all(|one| is_value(one)) => {
                Some(Self::Run {
                    name,
                    values: values.iter().map(|one| (*one).into()).collect(),
                })
            }
            ("stop", []) => Some(Self::Stop(name)),
            ("suspend", []) => Some(Self::Suspend(name)),
            ("resume", []) => Some(Self::Resume(name)),
            _ => None,
        }
    }
}

impl fmt::Display for Script {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Run { name, values } => {
                write!(f, "script run {name}")?;
                values.iter().try_for_each(|one| write!(f, " {one}"))
            }
            Self::Stop(name) => write!(f, "script stop {name}"),
            Self::Suspend(name) => write!(f, "script suspend {name}"),
            Self::Resume(name) => write!(f, "script resume {name}"),
        }
    }
}
