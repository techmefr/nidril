//! Newer packages for the whole system: built, shown, then activated as they
//! were shown.

use std::fmt;

const MARK: usize = 32;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Upgrade {
    /// Build a system with newer packages, without touching the one that runs.
    Prepare,
    /// Activate what was prepared, if it is still this one.
    Apply(String),
    /// Take the packages of before, with the configuration of today.
    Back,
    /// Restart the host, which a new kernel needs.
    Restart,
}

fn is_mark(text: &str) -> bool {
    text.len() == MARK && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'z'))
}

impl Upgrade {
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["prepare"] => Some(Self::Prepare),
            ["apply", mark] if is_mark(mark) => Some(Self::Apply((*mark).into())),
            ["back"] => Some(Self::Back),
            ["restart"] => Some(Self::Restart),
            _ => None,
        }
    }
}

impl fmt::Display for Upgrade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Prepare => f.write_str("upgrade prepare"),
            Self::Apply(mark) => write!(f, "upgrade apply {mark}"),
            Self::Back => f.write_str("upgrade back"),
            Self::Restart => f.write_str("upgrade restart"),
        }
    }
}
