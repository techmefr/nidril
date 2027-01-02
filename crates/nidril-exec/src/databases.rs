//! Databases opened for a while, and filled from a file. Only the digest of a
//! password comes this far: whoever asked made it and keeps it.

use std::fmt;

const MOST_HOURS: u8 = 24;
const LONGEST_FILE: usize = 100;
const SALT_BYTES: usize = 24;
const KEY_LETTERS: usize = 44;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Database {
    /// Let someone in until then, by the local socket alone.
    Lend {
        name: String,
        can_write: bool,
        hours: u8,
        digest: String,
    },
    /// Shut it before its time.
    Recall(String),
    /// Fill it, as long as it is empty, from a file left on the host.
    Load { name: String, file: String },
}

fn is_base64(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .trim_end_matches('=')
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
}

/// What PostgreSQL keeps of a password.
fn is_scram(digest: &str) -> bool {
    let Some(rest) = digest.strip_prefix("SCRAM-SHA-256$4096:") else {
        return false;
    };
    let Some((salt, keys)) = rest.split_once('$') else {
        return false;
    };
    keys.split_once(':').is_some_and(|(stored, server)| {
        is_base64(salt, SALT_BYTES)
            && is_base64(stored, KEY_LETTERS)
            && is_base64(server, KEY_LETTERS)
    })
}

/// What MariaDB keeps of one.
fn is_native(digest: &str) -> bool {
    digest.strip_prefix('*').is_some_and(|hex| {
        hex.len() == 40 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F'))
    })
}

fn is_file(name: &str) -> bool {
    name.len() <= LONGEST_FILE
        && name.starts_with(|first: char| first.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

impl Database {
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        let named = |name: &str| super::is_name(name).then(|| name.to_string());
        match words {
            ["lend", name, mode @ ("read" | "write"), hours, digest] => {
                let wanted: u8 = hours.parse().ok()?;
                let is_right = (1..=MOST_HOURS).contains(&wanted)
                    && wanted.to_string() == *hours
                    && (is_scram(digest) || is_native(digest));
                is_right.then_some(())?;
                Some(Self::Lend {
                    name: named(name)?,
                    can_write: *mode == "write",
                    hours: wanted,
                    digest: (*digest).into(),
                })
            }
            ["recall", name] => named(name).map(Self::Recall),
            ["load", name, file] if is_file(file) => Some(Self::Load {
                name: named(name)?,
                file: (*file).into(),
            }),
            _ => None,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Lend { name, .. } | Self::Recall(name) | Self::Load { name, .. } => name,
        }
    }
}

impl fmt::Display for Database {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lend {
                name,
                can_write,
                hours,
                digest,
            } => {
                let mode = if *can_write { "write" } else { "read" };
                write!(f, "lend {name} {mode} {hours} {digest}")
            }
            Self::Recall(name) => write!(f, "recall {name}"),
            Self::Load { name, file } => write!(f, "load {name} {file}"),
        }
    }
}
