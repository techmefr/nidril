//! Nothing new is published with a variable whose time is over. What is online is
//! left as it is, and so are going back and the previews, which have their own.

use crate::{stages::seconds, Outcome, Publisher};
use nidril_core::day;
use std::{fs, io, time::SystemTime};

const REVOKED: &str = "revoked";

/// Why this line refuses a publication, in names and dates only.
fn refusal(line: &str, today: u64) -> Outcome<Option<String>> {
    let words: Vec<&str> = line.split(' ').collect();
    let [name, owner, end] = words.as_slice() else {
        return Err("the ends of the variables are not readable".into());
    };
    let what = match *owner {
        "-" => format!("the variable {name}"),
        owner => format!("the variable {name}, given by {owner},"),
    };
    if *end == REVOKED {
        return Ok(Some(format!(
            "{what} was revoked: replace its value, then publish again"
        )));
    }
    let last = day::read(end).ok_or("the ends of the variables are not readable")?;
    Ok((last < today)
        .then(|| format!("{what} ended on {end}: replace its value, then publish again")))
}

impl Publisher {
    fn spent(&self) -> Outcome<Option<String>> {
        let Some(file) = &self.config.ends else {
            return Ok(None);
        };
        let text = match fs::read_to_string(file) {
            Ok(text) => text,
            // No variable was ever given an end here.
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("the ends of the variables are not read: {e}").into()),
        };
        let today = day::of(seconds(SystemTime::now()));
        for line in text.lines() {
            if let Some(refusal) = refusal(line, today)? {
                return Ok(Some(refusal));
            }
        }
        Ok(None)
    }

    /// Why what this job asks for is refused now, if it is.
    pub(crate) fn refused(&self, action: &str) -> Outcome<Option<String>> {
        let kind = action.split(' ').next().unwrap_or_default();
        // A release visitors are already being moved to was accepted before: no end
        // of a variable stops it half way.
        let is_new = matches!(kind, "git" | "content" | "promote" | "adopt");
        if is_new || kind == "advance" {
            if let Some(freeze) = self.frozen()? {
                return Ok(Some(freeze.refusal()));
            }
        }
        if is_new {
            return self.spent();
        }
        Ok(None)
    }
}
