//! Where an address points, as its zone says. One address at a time, and only
//! from the state that was looked at.

use std::fmt;

const MARK: usize = 16;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Dns {
    /// Have an address of this host point to it, if its zone is still as the
    /// mark says.
    Point { address: String, mark: String },
    /// Put back what was there before.
    Unpoint(String),
}

fn is_mark(text: &str) -> bool {
    text.len() == MARK && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Dns {
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["point", address, mark] if super::declare::is_domain(address) && is_mark(mark) => {
                Some(Self::Point {
                    address: (*address).into(),
                    mark: (*mark).into(),
                })
            }
            ["unpoint", address] if super::declare::is_domain(address) => {
                Some(Self::Unpoint((*address).into()))
            }
            _ => None,
        }
    }
}

impl fmt::Display for Dns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Point { address, mark } => write!(f, "point {address} {mark}"),
            Self::Unpoint(address) => write!(f, "unpoint {address}"),
        }
    }
}
