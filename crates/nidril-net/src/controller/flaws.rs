//! Where the correction of each known flaw stands. The flaws come from the
//! reports the hosts give, and what does not apply from their decisions: both
//! are learnt when an answer arrives, whoever asked for it.

use super::{boards::is_plain, Caller};
use nidril_exec::Action;
use nidril_store::{Accepted, Flaw, Job, Scan, Store, StoreError};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) const RESOURCE: &str = "vulnerabilities";
const NOT_APPLICABLE: &str = "not_applicable";
const STATES: [&str; 6] = [
    "new",
    "todo",
    "progress",
    "partial",
    "fixed",
    NOT_APPLICABLE,
];
/// Accepted for another reason, such as no fix yet, a flaw still applies.
const REASONS: [&str; 3] = ["protected", "unused", "mistaken"];
const EXPOSURES: [&str; 3] = ["public", "private", "none"];
const MAX_PERSON: usize = 80;
/// More than a host tells in one answer.
const MOST_FLAWS: usize = 500;

/// Which flaws. Every field narrows it.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct FlawPage {
    agent: Option<String>,
    application: Option<String>,
    state: Option<String>,
    person: Option<String>,
}

impl FlawPage {
    pub(super) fn is_right(&self) -> bool {
        self.state
            .as_deref()
            .is_none_or(|state| STATES.contains(&state))
    }

    pub(super) fn holds(&self, one: &Flaw) -> bool {
        let is = |asked: &Option<String>, value: &str| asked.as_ref().is_none_or(|a| a == value);
        is(&self.agent, &one.agent)
            && is(&self.application, &one.application)
            && is(&self.state, state_of(one))
            && is(&self.person, one.person.as_deref().unwrap_or_default())
    }
}

/// What is left out does not change.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FlawChange {
    pub(super) agent: String,
    pub(super) application: String,
    pub(super) flaw: String,
    #[serde(default)]
    state: Option<String>,
    /// Nobody when empty.
    #[serde(default)]
    person: Option<String>,
    #[serde(default)]
    reason: Option<String>,
}

impl FlawChange {
    fn accept(&self) -> String {
        let reason = self.reason.as_deref().unwrap_or_default();
        format!("accept {} {} {reason}", self.application, self.flaw)
    }

    fn reopen(&self) -> String {
        format!("reopen {} {}", self.application, self.flaw)
    }

    fn is_dropped(&self) -> bool {
        self.state.as_deref() == Some(NOT_APPLICABLE)
    }

    pub(super) fn is_right(&self) -> bool {
        let is_action = |text: &str| text.parse::<Action>().is_ok();
        let is_known = self
            .state
            .as_deref()
            .is_none_or(|state| STATES.contains(&state));
        let is_person = |name: &String| name.is_empty() || is_plain(name, MAX_PERSON);
        let is_reasoned = if self.is_dropped() {
            self.reason
                .as_deref()
                .is_some_and(|reason| REASONS.contains(&reason))
                && is_action(&self.accept())
        } else {
            self.reason.is_none()
        };
        (self.state.is_some() || self.person.is_some())
            && is_known
            && is_reasoned
            && self.person.as_ref().is_none_or(is_person)
            && is_action(&self.reopen())
    }

    /// For the audit trail: what it was, and what it becomes.
    pub(super) fn reference(&self, found: Option<&Flaw>) -> String {
        let mut text = format!("{} {}", self.application, self.flaw);
        if let Some(state) = &self.state {
            text += &format!(": {} to {state}", found.map_or("unknown", state_of));
        }
        if let Some(reason) = &self.reason {
            text += &format!(" ({reason})");
        }
        match self.person.as_deref() {
            Some("") => text += ", nobody in charge",
            Some(person) => text += &format!(", {person} in charge"),
            None => {}
        }
        text
    }

    /// What the host is told, when it is the one that keeps it.
    pub(super) fn action(&self, found: &Flaw) -> Option<String> {
        if self.is_dropped() {
            return Some(self.accept());
        }
        (self.state.is_some() && found.reason.is_some()).then(|| self.reopen())
    }

    pub(super) fn applied(self, found: Flaw, caller: Caller<'_>) -> Flaw {
        let is_dropped = self.is_dropped();
        let person = match self.person {
            Some(name) => Some(name.trim().to_string()).filter(|name| !name.is_empty()),
            None => found.person,
        };
        Flaw {
            state: self.state.filter(|_| !is_dropped).unwrap_or(found.state),
            person,
            changed_at: seconds(caller.now),
            changed_by: Some(caller.principal.into()),
            ..found
        }
    }
}

fn seconds(at: u64) -> i64 {
    i64::try_from(at).unwrap_or(i64::MAX)
}

/// What the host holds for not applicable stays so until it says otherwise.
pub(super) fn state_of(one: &Flaw) -> &str {
    if one.reason.is_some() {
        NOT_APPLICABLE
    } else {
        &one.state
    }
}

pub(super) fn told(one: &Flaw) -> Value {
    let words: Vec<&str> = one.line.split(' ').collect();
    let word = |place: usize| words.get(place).copied().unwrap_or("-");
    let known = |place: usize| Some(word(place)).filter(|word| *word != "-");
    json!({
        "agent": one.agent,
        "application": one.application,
        "flaw": one.flaw,
        "state": state_of(one),
        "person": one.person,
        "reason": one.reason,
        "until": one.until,
        "severity": word(1),
        "score": known(2),
        "exploited": word(3) == "exploited",
        "package": word(4),
        "version": known(5),
        "fixed_version": known(6),
        "exposure": one.exposure,
        "scanned_at": one.scanned_at,
        "changed_at": one.changed_at,
        "changed_by": one.changed_by,
    })
}

/// What an answer says of the flaws, when it is about them.
pub(super) fn learn(
    store: &mut Store,
    job: &Job,
    output: &str,
    now: u64,
) -> Result<(), StoreError> {
    let (agent, at) = (&job.target, seconds(now));
    match job.action.split(' ').collect::<Vec<_>>().as_slice() {
        ["vulnerabilities", application] => match scan(output, at) {
            Some(scan) => store.learn_scan(agent, application, &scan),
            None => Ok(()),
        },
        ["decisions"] => store.learn_accepted(agent, &accepted(output, at), at),
        ["accept", application, flaw, reason] if REASONS.contains(reason) => {
            let until = output.rsplit(' ').next().and_then(|end| end.parse().ok());
            let held = Some((*reason, until.unwrap_or(at)));
            store.judge_flaw(agent, application, flaw, held, &job.author, at)
        }
        // Put off or lived with, it still has to be corrected.
        ["postpone" | "accept", application, flaw, ..] | ["reopen", application, flaw] => {
            store.judge_flaw(agent, application, flaw, None, &job.author, at)
        }
        ["capabilities"] => {
            let names = value(output, "scanned").unwrap_or_default();
            // None may also mean that the reports could not be read.
            if names.is_empty() {
                return Ok(());
            }
            let names: Vec<String> = names.split(',').map(String::from).collect();
            store.keep_flaws_of(agent, &names)
        }
        _ => Ok(()),
    }
}

fn value<'a>(output: &'a str, name: &str) -> Option<&'a str> {
    output
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
}

/// The same flaw may be in several packages: the first, the most urgent, is told.
fn scan(output: &str, now: i64) -> Option<Scan> {
    let at: i64 = value(output, "scanned")?.parse().ok()?;
    let total: usize = value(output, "total")?.parse().ok()?;
    let lines: Vec<(&str, &str)> = output
        .lines()
        .filter(|line| line.split(' ').count() == 7)
        .filter_map(|line| Some((line.split_once(' ')?.0, line)))
        .filter(|(id, _)| format!("reopen a {id}").parse::<Action>().is_ok())
        .take(MOST_FLAWS)
        .collect();
    let mut found: Vec<(String, String)> = Vec::new();
    for (id, line) in &lines {
        if !found.iter().any(|(known, _)| known == id) {
            found.push(((*id).into(), (*line).into()));
        }
    }
    let exposure = value(output, "exposure").filter(|word| EXPOSURES.contains(word));
    Some(Scan {
        // A host ahead of its time would have the next reports ignored.
        at: at.min(now),
        exposure: exposure.unwrap_or("unknown").into(),
        is_whole: lines.len() >= total,
        found,
    })
}

fn accepted(output: &str, now: i64) -> Vec<Accepted> {
    output
        .lines()
        .filter_map(
            |line| match line.split(' ').collect::<Vec<_>>().as_slice() {
                [application, flaw, "accepted", reason, until, "held"]
                    if REASONS.contains(reason) =>
                {
                    Some(Accepted {
                        application: (*application).into(),
                        flaw: (*flaw).into(),
                        reason: (*reason).into(),
                        until: until.parse().ok()?,
                    })
                }
                _ => None,
            },
        )
        .filter(|one| one.until > now)
        .collect()
}
