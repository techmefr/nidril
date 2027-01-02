//! Panels somebody put together over what their applications and hosts measure.
//! A board only names what it shows: each panel is read with the rights of
//! whoever looks at it, so that it can be given to anyone.

use nidril_exec::Action;
use serde::{Deserialize, Serialize};

/// Raised when a board of before could no longer be read.
const VERSION: u32 = 1;
const MOST_PANELS: usize = 24;
const MAX_NAME: usize = 40;
const MAX_TITLE: usize = 80;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Board {
    version: u32,
    pub(super) name: String,
    panels: Vec<Panel>,
}

/// The host is the one it was made for: another instance finds its own.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Panel {
    Measure {
        title: String,
        host: String,
        application: String,
        measure: String,
        hours: u32,
    },
    Host {
        title: String,
        host: String,
        measure: String,
        hours: u32,
    },
    Journal {
        title: String,
        host: String,
        application: String,
        #[serde(default)]
        words: String,
    },
}

pub(super) fn is_plain(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= most && !text.chars().any(char::is_control)
}

pub(super) fn is_slug(text: &str) -> bool {
    (1..=MAX_NAME).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_action(text: &str) -> bool {
    text.parse::<Action>().is_ok()
}

impl Panel {
    fn is_right(&self) -> bool {
        let (title, host) = match self {
            Self::Measure { title, host, .. }
            | Self::Host { title, host, .. }
            | Self::Journal { title, host, .. } => (title, host),
        };
        let is_readable = match self {
            Self::Measure {
                application,
                measure,
                hours,
                ..
            } => is_action(&format!("draw {application} {measure} {hours}h")),
            Self::Host { measure, hours, .. } => {
                is_action(&format!("draw host {measure} {hours}h"))
            }
            Self::Journal {
                application, words, ..
            } => {
                is_action(&format!("logs {application}"))
                    && (words.is_empty() || is_action(&format!("find {application} {words}")))
            }
        };
        is_plain(title, MAX_TITLE) && is_plain(host, MAX_TITLE) && is_readable
    }
}

impl Board {
    pub(super) fn is_right(&self) -> bool {
        self.version == VERSION
            && is_slug(&self.name)
            && self.panels.len() <= MOST_PANELS
            && self.panels.iter().all(Panel::is_right)
    }
}
