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
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    os::unix::fs::PermissionsExt,
    path::Path,
};

/// They hold in one answer of the executor.
const TOLD: usize = 15;
/// What is kept of a journal: its end, where a failure is told.
const KEPT: u64 = 16 * 1024;
/// Read by the group of the directory, and by nobody else.
/// A shorter value is found in any text: hiding it would hide the journal.
const SHORTEST_HIDDEN: usize = 6;
const MODE: u32 = 0o640;
const BOARD: &str = "board";
const JOURNAL: &str = "log-";
const HIDDEN: &str = "[hidden]";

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

/// The end of a journal and the number of its first line. Lines are whole: one
/// cut in two could show half of a secret, which nothing would recognise.
fn end(path: &Path, is_ended: bool) -> io::Result<(usize, String)> {
    let mut file = match fs::File::open(path) {
        Ok(file) => BufReader::new(file),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((0, String::new())),
        Err(e) => return Err(e),
    };
    let mut skipped = file.get_ref().metadata()?.len().saturating_sub(KEPT);
    let is_cut = skipped > 0;
    let mut first = 0;
    while skipped > 0 {
        let read = file.fill_buf()?;
        let taken = read
            .len()
            .min(usize::try_from(skipped).unwrap_or(usize::MAX));
        if taken == 0 {
            break;
        }
        first += read[..taken].iter().filter(|b| **b == b'\n').count();
        file.consume(taken);
        skipped -= taken as u64;
    }
    let mut text = Vec::new();
    file.take(KEPT).read_to_end(&mut text)?;
    if is_cut {
        let line = text.iter().position(|b| *b == b'\n');
        text.drain(..line.map_or(text.len(), |at| at + 1));
        first += usize::from(line.is_some());
    }
    if !is_ended {
        let whole = text.iter().rposition(|b| *b == b'\n');
        text.truncate(whole.map_or(0, |at| at + 1));
    }
    Ok((first, String::from_utf8_lossy(&text).into_owned()))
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

    /// The values this publisher hands to builds or is called with, wherever a
    /// build prints them. One of several lines is hidden line by line.
    fn hidden(&self, text: &str) -> String {
        let secrets = &self.secrets;
        let own = [
            Some(&secrets.webhook),
            secrets.cms.as_ref(),
            secrets.refresh.as_ref(),
        ];
        let mut values: Vec<&str> = own
            .into_iter()
            .flatten()
            .filter_map(|value| std::str::from_utf8(value).ok())
            .chain(secrets.build.values().map(String::as_str))
            .flat_map(str::lines)
            .map(str::trim)
            .filter(|line| line.len() >= SHORTEST_HIDDEN)
            .collect();
        // One may hold another.
        values.sort_by_key(|value| std::cmp::Reverse(value.len()));
        values
            .into_iter()
            .fold(text.into(), |text, value| text.replace(value, HIDDEN))
    }

    /// Its state and its steps, then the end of what it wrote, and its report
    /// once nothing more will come before it.
    fn journal(&self, job: &Job, report: &str, ended: Option<i64>) -> Outcome<String> {
        let is_ended = job.state != JobState::Running;
        let (first, mut text) = end(&self.log(job.id), is_ended)?;
        if is_ended {
            text += &format!("\n{report}\n");
        }
        let state = word(job.state, report);
        let steps = self.steps(job.id);
        let mut head = format!("journal {state} {first}\n");
        for (at, (step, begun)) in steps.iter().enumerate() {
            let next = steps.get(at + 1).map(|(_, at)| *at);
            let how = match (next, state) {
                (Some(_), _) | (None, "skipped") => "succeeded",
                (None, state) => state,
            };
            let over = next
                .or(ended)
                .map_or("-".into(), |over| over.max(*begun).to_string());
            head += &format!("step {step} {begun} {over} {how}\n");
        }
        Ok(format!("{head}\n{}", self.hidden(&text)))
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
                let ended = is_over(job.state)
                    .then(|| store.times(job.id))
                    .transpose()?
                    .and_then(|times| times.last().map(|(_, at)| *at));
                let text = self.journal(&job, &report, ended)?;
                let path = directory.join(format!("{JOURNAL}{}", job.id));
                write(&path, text.as_bytes())?;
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
