//! Nothing new goes live for a while, for a reason told to whoever asks.

use crate::{
    stages::{put, seconds},
    Event, Outcome, Publisher,
};
use std::{fs, io, path::PathBuf, time::SystemTime};

const LONGEST_HOURS: u64 = 30 * 24;
const HOUR: u64 = 3600;
const LONGEST_REASON: usize = 800;

/// Until when, in seconds, and why.
#[derive(Debug, Eq, PartialEq)]
pub struct Freeze {
    pub until: u64,
    pub reason: String,
}

impl Freeze {
    pub(crate) fn refusal(&self) -> String {
        format!("publications are frozen: {}", self.reason)
    }
}

impl Event {
    /// What visitors would see change. A branch under review is not that, and
    /// giving a release up goes back to what they had.
    fn goes_live(&self) -> bool {
        matches!(
            self,
            Self::Git(_)
                | Self::Content(_)
                | Self::Promote(_)
                | Self::Adopt { .. }
                | Self::Advance { .. }
        )
    }
}

impl Publisher {
    fn freeze_file(&self) -> PathBuf {
        self.config.state.join("frozen")
    }

    pub fn freeze(&self, hours: u64, reason: &str) -> Outcome<()> {
        let reason = reason.trim();
        if !(1..=LONGEST_HOURS).contains(&hours) {
            return Err(format!("from 1 to {LONGEST_HOURS} hours").into());
        }
        if reason.is_empty() || reason.len() > LONGEST_REASON || reason.contains(char::is_control) {
            return Err("a reason is expected, on one line".into());
        }
        let until = seconds(SystemTime::now()) + hours * HOUR;
        put(&self.freeze_file(), &format!("{until} {reason}"))
    }

    pub fn thaw(&self) -> Outcome<()> {
        match fs::remove_file(self.freeze_file()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// The freeze of the moment. An unreadable one is an error: it still holds.
    pub fn frozen(&self) -> Outcome<Option<Freeze>> {
        let text = match fs::read_to_string(self.freeze_file()) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let (until, reason) = text.split_once(' ').ok_or("the freeze is not readable")?;
        let until = until.parse()?;
        Ok((seconds(SystemTime::now()) < until).then(|| Freeze {
            until,
            reason: reason.into(),
        }))
    }

    pub(crate) fn freeze_on(&self, event: &Event) -> Outcome<Option<Freeze>> {
        if event.goes_live() {
            self.frozen()
        } else {
            Ok(None)
        }
    }
}
