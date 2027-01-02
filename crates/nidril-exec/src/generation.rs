//! The systems a host keeps: one of them may be set apart, under a name, so
//! that no clean-up takes it.

use std::fmt;

use crate::declare::is_name;

const MOST_DIGITS: usize = 9;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Generation {
    /// Keep this one, whatever is cleaned up.
    Keep { number: u32, name: String },
    /// Leave it to the clean-ups again.
    Release(u32),
}

/// As the host writes it: no sign, no zero before.
fn number(text: &str) -> Option<u32> {
    let is_plain = !text.starts_with('0')
        && text.len() <= MOST_DIGITS
        && text.bytes().all(|b| b.is_ascii_digit());
    is_plain.then(|| text.parse().ok()).flatten()
}

impl Generation {
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["keep", at, name] if is_name(name) => Some(Self::Keep {
                number: number(at)?,
                name: (*name).into(),
            }),
            ["release", at] => number(at).map(Self::Release),
            _ => None,
        }
    }
}

impl fmt::Display for Generation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Keep { number, name } => write!(f, "generation keep {number} {name}"),
            Self::Release(number) => write!(f, "generation release {number}"),
        }
    }
}
