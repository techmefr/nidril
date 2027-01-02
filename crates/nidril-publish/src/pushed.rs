//! Commits pushed straight to the host, by the holder of a key: nothing is asked
//! of a forge, and who pushed waits for the outcome.

use crate::{events::Event, pipeline::Publisher, stages, Outcome};
use nidril_core::{job::JobState, Revision};
use nidril_store::Job;
use std::{
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const PUSHED: &str = "push:";
/// Left in the message of a commit made from a folder, by `nidril-deploy`.
const TRAILER: &str = "--format=%(trailers:key=Nidril-State,valueonly)";
const COMMITTED: &str = "committed";
const STATES: [&str; 2] = ["modified", "folder"];

pub(crate) fn is_label(text: &str) -> bool {
    (1..=40).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Publisher {
    pub(crate) fn take_push(&self, who: &str, branch: &str, after: Revision) -> Outcome<String> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let event = Event::of_branch(&self.config, branch, after, now.to_string())
            .map_err(|_| "this branch is not published")?;
        let (id, is_new) = self.accept_by(&event, &format!("{PUSHED}{who}"))?;
        let (state, report) = self.job(id)?;
        match state {
            JobState::Failed if is_new => Err(report.into()),
            _ if is_new => Ok(format!("asked, job {id}")),
            _ => Ok(format!("this commit was asked for already, job {id}")),
        }
    }

    /// Tell who pushed how it ended.
    pub(crate) fn answer_push(&self, job: &Job, state: JobState, report: &str) -> Outcome<()> {
        let Some(desk) = self.desk().filter(|_| job.author.starts_with(PUSHED)) else {
            return Ok(());
        };
        let reason = report.lines().last().unwrap_or_default();
        let told = match state {
            JobState::Succeeded => "ok\n".into(),
            _ => format!("failed\n{reason}\n"),
        };
        stages::put(&desk.join("done").join(format!("job-{}", job.id)), &told)
    }
}

/// Whether what was pushed is a commit as it was made, or a folder as it was.
pub(crate) fn state(tree: &Path, job: &Job) -> Option<&'static str> {
    if !job.author.starts_with(PUSHED) {
        return None;
    }
    let told = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(["log", "-1", TRAILER])
        .output()
        .ok()?;
    let told = String::from_utf8_lossy(&told.stdout);
    let found = STATES.into_iter().find(|state| *state == told.trim());
    Some(found.unwrap_or(COMMITTED))
}
