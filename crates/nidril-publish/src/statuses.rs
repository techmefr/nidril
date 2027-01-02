//! What became of each commit, for the forge to show. Only written here: the
//! token of the forge is held by another service, out of reach of the builds.

use crate::{
    pipeline::{preview_name, Publisher},
    Outcome,
};
use nidril_core::{job::JobState, Revision};
use nidril_store::Job;
use std::{collections::BTreeSet, fs, path::Path};

/// Older publications are not told again.
const TOLD: usize = 20;

fn word(state: JobState) -> Option<&'static str> {
    match state {
        JobState::Requested | JobState::Planned | JobState::Queued | JobState::Running => {
            Some("pending")
        }
        JobState::Succeeded => Some("success"),
        JobState::Failed | JobState::Cancelled => Some("failure"),
        // In doubt, or given up: nothing is claimed.
        _ => None,
    }
}

impl Publisher {
    /// `live` or the address of the preview, then the commit.
    fn told(&self, job: &Job) -> Option<(String, Revision)> {
        let action = job.action.split(" retry ").next()?;
        let (kind, value) = action.split_once(' ')?;
        match kind {
            "git" => Some(("live".into(), value.parse().ok()?)),
            "preview" => {
                let (commit, branch) = value.split_once(' ')?;
                let previews = self.config.previews.as_ref()?;
                let address = previews.address(&preview_name(branch));
                Some((address, commit.parse().ok()?))
            }
            _ => None,
        }
    }

    /// One line per commit and place, as its latest publication left it.
    pub fn statuses(&self) -> Outcome<String> {
        let mut jobs = self.store()?.jobs(usize::MAX)?;
        jobs.sort_by_key(|job| std::cmp::Reverse(job.id));
        let mut seen = BTreeSet::new();
        let mut lines = String::new();
        for job in jobs {
            let Some((place, commit)) = self.told(&job) else {
                continue;
            };
            if !seen.insert((place.clone(), commit.to_string())) {
                continue;
            }
            if let Some(state) = word(job.state) {
                lines += &format!("{commit} {state} {place}\n");
            }
            if seen.len() == TOLD {
                break;
            }
        }
        Ok(lines)
    }

    /// Write them, only when something changed.
    pub(crate) fn note_statuses(&self, file: &Path) -> Outcome<()> {
        let lines = self.statuses()?;
        if fs::read_to_string(file).is_ok_and(|known| known == lines) {
            return Ok(());
        }
        let next = file.with_extension("next");
        fs::write(&next, lines)?;
        Ok(fs::rename(&next, file)?)
    }
}
