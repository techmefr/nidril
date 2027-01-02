//! The latest publications, and the journal of each, for the console to show.

use crate::{
    pipeline::{field, preview_name, Publisher},
    Outcome,
};
use nidril_core::{job::JobState, Revision};
use nidril_store::{Job, Store};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read, Seek, SeekFrom},
    os::unix::fs::PermissionsExt,
    path::Path,
};

/// They hold in one answer of the executor.
const TOLD: usize = 15;
/// What is kept of a journal: its end, where a failure is told.
const KEPT: u64 = 16 * 1024;
/// Read by the group of the directory, and by nobody else.
const MODE: u32 = 0o640;
const BOARD: &str = "board";
const JOURNAL: &str = "log-";

fn write(path: &Path, content: &[u8]) -> Outcome<()> {
    let next = path.with_extension("next");
    fs::write(&next, content)?;
    fs::set_permissions(&next, fs::Permissions::from_mode(MODE))?;
    Ok(fs::rename(&next, path)?)
}

pub(crate) fn tail(path: &Path) -> io::Result<String> {
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e),
    };
    let skipped = file.metadata()?.len().saturating_sub(KEPT);
    file.seek(SeekFrom::Start(skipped))?;
    let mut text = Vec::new();
    file.take(KEPT).read_to_end(&mut text)?;
    let text = String::from_utf8_lossy(&text);
    // The first line was cut in two.
    let whole = match skipped {
        0 => &text,
        _ => text.split_once('\n').map_or("", |(_, rest)| rest),
    };
    Ok(whole.into())
}

fn word(state: JobState, report: &str) -> &'static str {
    match state {
        JobState::Succeeded if report.contains("skipped=") => "skipped",
        JobState::Succeeded => "succeeded",
        JobState::Running => "running",
        JobState::Failed => "failed",
        JobState::Cancelled => "cancelled",
        JobState::Unknown => "unknown",
        _ => "queued",
    }
}

fn is_over(state: JobState) -> bool {
    matches!(
        state,
        JobState::Succeeded | JobState::Failed | JobState::Cancelled
    )
}

impl Publisher {
    /// Where it goes, and its commit once known. Nothing for what is not a build.
    fn built(job: &Job, report: &str) -> Option<(String, Option<Revision>)> {
        let action = job.action.split(" retry ").next()?;
        let (kind, value) = action.split_once(' ')?;
        match kind {
            "git" => Some(("live".into(), value.parse().ok())),
            "content" => Some(("live".into(), field(report, "commit="))),
            "adopt" => Some(("live".into(), value.split(' ').nth(1)?.parse().ok())),
            "preview" => {
                let (commit, branch) = value.split_once(' ')?;
                Some((preview_name(branch), commit.parse().ok()))
            }
            _ => None,
        }
    }

    pub(crate) fn is_build(job: &Job) -> bool {
        Self::built(job, "").is_some()
    }

    fn line(store: &Store, job: &Job, report: &str) -> Outcome<Option<String>> {
        let Some((place, commit)) = Self::built(job, report) else {
            return Ok(None);
        };
        let times = store.times(job.id)?;
        let asked = times.first().map(|(_, at)| *at);
        let started = times
            .iter()
            .rev()
            .find(|(state, _)| *state == JobState::Running)
            .map(|(_, at)| *at);
        let ended = is_over(job.state)
            .then(|| times.last().map(|(_, at)| *at))
            .flatten();
        let shown = |at: Option<i64>| at.map_or("-".into(), |at| at.to_string());
        Ok(Some(format!(
            "{} {} {place} {} {} {} {}\n",
            job.id,
            word(job.state, report),
            commit.map_or("-".into(), |commit| commit.to_string()),
            shown(asked),
            shown(started),
            shown(ended),
        )))
    }

    /// Write the list and the journals, the one of a build under way each time.
    /// `told` holds the publications whose journal will not change again.
    pub fn note_builds(&self, directory: &Path, told: &mut BTreeSet<i64>) -> Outcome<()> {
        let store = self.store()?;
        let mut jobs = store.jobs(usize::MAX)?;
        jobs.sort_by_key(|job| std::cmp::Reverse(job.id));
        let mut lines = self.frozen()?.map_or(String::new(), |freeze| {
            format!("frozen {} {}\n", freeze.until, freeze.reason)
        });
        let mut listed = BTreeSet::new();
        for job in jobs {
            let report = store.output(job.id)?.unwrap_or_default();
            let Some(line) = Self::line(&store, &job, &report)? else {
                continue;
            };
            lines += &line;
            listed.insert(job.id);
            if !told.contains(&job.id) {
                let text = tail(&self.log(job.id))?;
                let path = directory.join(format!("{JOURNAL}{}", job.id));
                write(&path, format!("{text}\n{report}\n").as_bytes())?;
                if is_over(job.state) {
                    told.insert(job.id);
                }
            }
            if listed.len() == TOLD {
                break;
            }
        }
        told.retain(|id| listed.contains(id));
        let board = directory.join(BOARD);
        if !fs::read_to_string(&board).is_ok_and(|known| known == lines) {
            write(&board, lines.as_bytes())?;
        }
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let id = entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_prefix(JOURNAL)?.parse::<i64>().ok());
            if id.is_some_and(|id| !listed.contains(&id)) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
}
