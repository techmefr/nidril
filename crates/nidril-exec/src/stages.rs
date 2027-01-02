//! Releases shown to a growing share of the visitors. Their publisher decides and
//! tells: it is only asked, on the desk it keeps for that.

use crate::{first_lines, inbox, is_name};
use nidril_core::Revision;
use std::{collections::BTreeMap, fmt, fs, io::Read, path::PathBuf};

const MAX_LINE: u64 = 1024;

/// What is asked of a release under way. It names what the asker saw, so that a
/// request repeated or late changes nothing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Step {
    /// Go from this share of the visitors to the next one.
    Advance {
        application: String,
        release: Revision,
        from: u8,
    },
    /// Send everyone back to the live release.
    Abandon {
        application: String,
        release: Revision,
    },
    /// Have a page made again, whose copies are kept.
    Refresh {
        application: String,
        path: String,
    },
    /// Send the pages of an old release to the live one.
    Drop {
        application: String,
        release: Revision,
    },
    /// Stop a publication waiting or being built.
    Halt {
        application: String,
        build: u32,
    },
    /// Let nothing new go live for some hours, and say why.
    Freeze {
        application: String,
        hours: u16,
        reason: String,
    },
    Thaw {
        application: String,
    },
    /// Build and serve what its branch holds now.
    Publish {
        application: String,
    },
    /// Serve what a preview shows, as it is. Both are named, so that an approval
    /// holds for this commit and these bytes only.
    Promote {
        application: String,
        preview: String,
        commit: Revision,
        sealed: Revision,
    },
    /// Try again one that failed or was stopped.
    Rebuild {
        application: String,
        build: u32,
    },
}

impl Step {
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["advance", name, release, from] if is_name(name) => Some(Self::Advance {
                application: (*name).into(),
                release: release.parse().ok()?,
                from: from
                    .parse()
                    .ok()
                    .filter(|share: &u8| (1..=100).contains(share) && share.to_string() == *from)?,
            }),
            ["abandon", name, release] if is_name(name) => Some(Self::Abandon {
                application: (*name).into(),
                release: release.parse().ok()?,
            }),
            ["drop", name, release] if is_name(name) => Some(Self::Drop {
                application: (*name).into(),
                release: release.parse().ok()?,
            }),
            ["freeze", name, hours, reason @ ..] if is_name(name) && is_reason(reason) => {
                Some(Self::Freeze {
                    application: (*name).into(),
                    hours: hours.parse().ok().filter(|count: &u16| {
                        (1..=LONGEST_FREEZE).contains(count) && count.to_string() == *hours
                    })?,
                    reason: reason.join(" "),
                })
            }
            ["publish", name] if is_name(name) => Some(Self::Publish {
                application: (*name).into(),
            }),
            ["promote", name, preview, commit, sealed]
                if is_name(name) && is_preview(preview) && sealed.len() == DIGEST =>
            {
                Some(Self::Promote {
                    application: (*name).into(),
                    preview: (*preview).into(),
                    commit: commit.parse().ok()?,
                    sealed: sealed.parse().ok()?,
                })
            }
            ["thaw", name] if is_name(name) => Some(Self::Thaw {
                application: (*name).into(),
            }),
            [word @ ("halt" | "rebuild"), name, build] if is_name(name) => {
                let application = (*name).into();
                let build = build
                    .parse()
                    .ok()
                    .filter(|number: &u32| number.to_string() == *build)?;
                Some(if *word == "halt" {
                    Self::Halt { application, build }
                } else {
                    Self::Rebuild { application, build }
                })
            }
            ["refresh", name, path] if is_name(name) && is_address(path) => Some(Self::Refresh {
                application: (*name).into(),
                path: (*path).into(),
            }),
            _ => None,
        }
    }

    pub fn application(&self) -> &str {
        match self {
            Self::Advance { application, .. }
            | Self::Abandon { application, .. }
            | Self::Drop { application, .. }
            | Self::Halt { application, .. }
            | Self::Rebuild { application, .. }
            | Self::Freeze { application, .. }
            | Self::Thaw { application }
            | Self::Publish { application }
            | Self::Promote { application, .. }
            | Self::Refresh { application, .. } => application,
        }
    }

    pub(crate) fn pass(&self, desks: &BTreeMap<String, PathBuf>) -> Result<String, String> {
        let desk = desks
            .get(self.application())
            .ok_or("this application is not enabled for it on this host")?;
        inbox::pass(&self.to_string(), desk)
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Advance {
                application,
                release,
                from,
            } => write!(f, "advance {application} {release} {from}"),
            Self::Abandon {
                application,
                release,
            } => write!(f, "abandon {application} {release}"),
            Self::Drop {
                application,
                release,
            } => write!(f, "drop {application} {release}"),
            Self::Freeze {
                application,
                hours,
                reason,
            } => write!(f, "freeze {application} {hours} {reason}"),
            Self::Publish { application } => write!(f, "publish {application}"),
            Self::Promote {
                application,
                preview,
                commit,
                sealed,
            } => write!(f, "promote {application} {preview} {commit} {sealed}"),
            Self::Thaw { application } => write!(f, "thaw {application}"),
            Self::Halt { application, build } => write!(f, "halt {application} {build}"),
            Self::Rebuild { application, build } => write!(f, "rebuild {application} {build}"),
            Self::Refresh { application, path } => write!(f, "refresh {application} {path}"),
        }
    }
}

const DIGEST: usize = 64;
const LONGEST_PREVIEW: usize = 63;

pub(crate) fn is_preview(name: &str) -> bool {
    (1..=LONGEST_PREVIEW).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `<preview> <commit> <digest> <state>`, as the publisher last told it.
pub(crate) fn is_version(line: &str) -> bool {
    const STATES: [&str; 6] = ["ready", "moved", "online", "apart", "variables", "settings"];
    let words: Vec<&str> = line.split(' ').collect();
    let [preview, commit, sealed, state] = words.as_slice() else {
        return false;
    };
    is_preview(preview)
        && commit.parse::<Revision>().is_ok()
        && sealed.len() == DIGEST
        && sealed.parse::<Revision>().is_ok()
        && STATES.contains(state)
}

/// Hours, a month at most.
const LONGEST_FREEZE: u16 = 720;

pub(crate) fn is_reason(words: &[&str]) -> bool {
    const MOST_WORDS: usize = 24;
    const LONGEST_WORD: usize = 32;
    const LONGEST: usize = 800;
    let is_word = |word: &&str| {
        (1..=LONGEST_WORD).contains(&word.chars().count()) && !word.contains(char::is_control)
    };
    let length: usize = words.iter().map(|word| word.len() + 1).sum();
    (1..=MOST_WORDS).contains(&words.len()) && length <= LONGEST && words.iter().all(is_word)
}

/// Its publisher then says whether copies of it are kept.
fn is_address(path: &str) -> bool {
    const LONGEST: usize = 900;
    path.starts_with('/') && path.len() <= LONGEST && path.bytes().all(|b| b.is_ascii_graphic())
}

/// One line for each application, as its publisher last told it.
pub(crate) fn list(desks: &BTreeMap<String, PathBuf>, told: &str) -> Result<String, String> {
    if desks.is_empty() {
        return Err("this is not enabled on this host".into());
    }
    let read = |desk: &PathBuf| {
        let mut text = String::new();
        fs::File::open(desk.join(told))
            .and_then(|file| file.take(MAX_LINE).read_to_string(&mut text))
            .ok()?;
        text.lines().next().map(str::to_string)
    };
    let lines: Vec<String> = desks
        .iter()
        .map(|(name, desk)| format!("{name} {}", read(desk).unwrap_or("state=unread".into())))
        .collect();
    Ok(first_lines(&lines.join("\n")))
}
