//! What was decided of a known flaw: put off for some days, or accepted for a
//! year. A decision covers what was known that day, and stops when that changes.

use std::{
    fmt, fs, io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const DAY: u64 = 86_400;
const LONGEST_DELAY: u64 = 180;
const ACCEPTED_DAYS: u64 = 365;
const LONGEST_ID: usize = 64;
const NO_FIX: &str = "nofix";
/// Nothing free-form: a reason is shown in the language of who reads it.
const REASONS: [&str; 5] = ["planned", NO_FIX, "protected", "unused", "mistaken"];
const FILE: &str = "status";

#[derive(Clone, Debug, Eq, PartialEq)]
enum Choice {
    Postpone { days: u64, reason: String },
    Accept { reason: String },
    Reopen,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Decision {
    application: String,
    flaw: String,
    choice: Choice,
}

fn is_flaw(id: &str) -> bool {
    (1..=LONGEST_ID).contains(&id.len())
        && id.starts_with(|c: char| c.is_ascii_uppercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._:".contains(&b))
}

fn days_of(text: &str) -> Option<u64> {
    let days = text.parse().ok()?;
    ((1..=LONGEST_DELAY).contains(&days) && days.to_string() == text).then_some(days)
}

impl Decision {
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        let known = |reason: &str| REASONS.contains(&reason).then(|| reason.to_string());
        let (application, flaw, choice) = match words {
            ["postpone", application, flaw, days, reason] => {
                let (days, reason) = (days_of(days)?, known(reason)?);
                (application, flaw, Choice::Postpone { days, reason })
            }
            ["accept", application, flaw, reason] => {
                let reason = known(reason)?;
                (application, flaw, Choice::Accept { reason })
            }
            ["reopen", application, flaw] => (application, flaw, Choice::Reopen),
            _ => return None,
        };
        (super::is_name(application) && is_flaw(flaw)).then(|| Self {
            application: (*application).into(),
            flaw: (*flaw).into(),
            choice,
        })
    }

    pub(crate) fn write(&self, reports: &Path, directory: &Path) -> Result<String, String> {
        let Self {
            application, flaw, ..
        } = self;
        let mut kept = read(directory)?;
        let before = kept.len();
        kept.retain(|one| !(one.application == *application && one.flaw == *flaw));
        let (kind, days, reason) = match &self.choice {
            Choice::Reopen if kept.len() == before => {
                return Err("nothing was decided of it".into())
            }
            Choice::Reopen => {
                save(directory, &kept)?;
                return Ok(format!("{application} {flaw}: open again"));
            }
            Choice::Postpone { days, reason } => ("postponed", *days, reason),
            Choice::Accept { reason } => ("accepted", ACCEPTED_DAYS, reason),
        };
        let seen = Seen::of(reports, application, flaw)
            .map_err(|_| "nothing for this application yet")?
            .ok_or("this flaw is not in the last report")?;
        if reason == NO_FIX && seen.is_fixed {
            return Err("a fixed version exists: give another reason".into());
        }
        let until = now() + days * DAY;
        // What was repaired needs no decision any more, and leaves room.
        kept.retain(|one| !matches!(Seen::of(reports, &one.application, &one.flaw), Ok(None)));
        kept.push(Kept {
            application: application.clone(),
            flaw: flaw.clone(),
            kind: kind.into(),
            reason: reason.clone(),
            until,
            reach: seen.reach,
            is_exploited: seen.is_exploited,
        });
        kept.sort_by(|a, b| (&a.application, &a.flaw).cmp(&(&b.application, &b.flaw)));
        // One that cannot be told in a reply would be forgotten by everyone.
        if told(&kept, reports).len() >= super::JOURNAL_BYTES {
            return Err("too many decisions on this host: correct some flaws first".into());
        }
        save(directory, &kept)?;
        Ok(format!("{application} {flaw}: {kind} until {until}"))
    }
}

impl fmt::Display for Decision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            application,
            flaw,
            choice,
        } = self;
        match choice {
            Choice::Postpone { days, reason } => {
                write!(f, "postpone {application} {flaw} {days} {reason}")
            }
            Choice::Accept { reason } => write!(f, "accept {application} {flaw} {reason}"),
            Choice::Reopen => write!(f, "reopen {application} {flaw}"),
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// Who can reach the application; what is not known counts as anyone.
fn reach_of(exposure: &str) -> u8 {
    match exposure {
        "none" => 0,
        "private" => 1,
        _ => 2,
    }
}

/// What the last report says of one flaw.
struct Seen {
    reach: u8,
    is_exploited: bool,
    is_fixed: bool,
}

impl Seen {
    fn of(reports: &Path, application: &str, flaw: &str) -> io::Result<Option<Self>> {
        let text = fs::read_to_string(reports.join(application))?;
        let exposure = text.lines().find_map(|line| line.strip_prefix("exposure="));
        let lines: Vec<Vec<&str>> = text
            .lines()
            .map(|line| line.split(' ').collect::<Vec<_>>())
            .filter(|words| words.len() == 7 && words[0] == flaw)
            .collect();
        Ok((!lines.is_empty()).then(|| Self {
            reach: reach_of(exposure.unwrap_or_default()),
            is_exploited: lines.iter().any(|words| words[3] == "exploited"),
            is_fixed: lines.iter().any(|words| words[6] != "-"),
        }))
    }
}

struct Kept {
    application: String,
    flaw: String,
    kind: String,
    reason: String,
    until: u64,
    reach: u8,
    is_exploited: bool,
}

impl Kept {
    fn parse(line: &str) -> Option<Self> {
        let words: Vec<&str> = line.split(' ').collect();
        let [application, flaw, kind, reason, until, reach, exploited] = words.as_slice() else {
            return None;
        };
        Some(Self {
            application: (*application).into(),
            flaw: (*flaw).into(),
            kind: (*kind).into(),
            reason: (*reason).into(),
            until: until.parse().ok()?,
            reach: reach.parse().ok()?,
            is_exploited: *exploited == "exploited",
        })
    }

    fn line(&self) -> String {
        let exploited = if self.is_exploited { "exploited" } else { "-" };
        format!(
            "{} {} {} {} {} {} {exploited}\n",
            self.application, self.flaw, self.kind, self.reason, self.until, self.reach
        )
    }

    /// Whether the decision still stands, or why it does not.
    fn state(&self, reports: &Path) -> &'static str {
        match Seen::of(reports, &self.application, &self.flaw) {
            Err(_) => "unread",
            Ok(None) => "gone",
            Ok(Some(seen)) if seen.is_exploited && !self.is_exploited => "exploited",
            Ok(Some(seen)) if seen.reach > self.reach => "exposed",
            Ok(Some(seen)) if seen.is_fixed && self.reason == NO_FIX => "fixable",
            Ok(Some(_)) if now() >= self.until => "ended",
            Ok(Some(_)) => "held",
        }
    }
}

fn read(directory: &Path) -> Result<Vec<Kept>, String> {
    let text = match fs::read_to_string(directory.join(FILE)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        other => other.map_err(|e| format!("decisions unreadable: {}", e.kind()))?,
    };
    text.lines()
        .map(|line| Kept::parse(line).ok_or_else(|| "decisions unreadable".to_string()))
        .collect()
}

fn save(directory: &Path, kept: &[Kept]) -> Result<(), String> {
    let draft = directory.join(".next");
    fs::write(&draft, kept.iter().map(Kept::line).collect::<String>())
        .and_then(|()| fs::rename(&draft, directory.join(FILE)))
        .map_err(|e| format!("not written: {}", e.kind()))
}

fn told(kept: &[Kept], reports: &Path) -> String {
    let line = |one: &Kept| {
        let Kept {
            application,
            flaw,
            kind,
            reason,
            until,
            ..
        } = one;
        let state = one.state(reports);
        format!("{application} {flaw} {kind} {reason} {until} {state}")
    };
    kept.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// Every decision of this host, and whether it still stands.
pub(crate) fn list(reports: &Path, directory: &Path) -> Result<String, String> {
    Ok(told(&read(directory)?, reports))
}
