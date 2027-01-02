//! How far a publication is: its steps, with the moment each one began.

use crate::pipeline::Publisher;
use std::{
    cell::Cell,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) const FETCH: &str = "fetch";
pub(crate) const BUILD: &str = "build";
pub(crate) const BEFORE: &str = "before";
pub(crate) const CHECK: &str = "check";
pub(crate) const SWITCH: &str = "switch";
pub(crate) const AFTER: &str = "after";
const INSTALL: &str = "install";
/// Said by a build that installs first. Whatever else says it only moves where
/// its own build is shown to be.
pub(crate) const INSTALLS: &str = "-- install --";
pub(crate) const BUILDS: &str = "-- build --";

impl Publisher {
    fn steps_file(&self, id: i64) -> PathBuf {
        self.config.state.join(format!("job-{id}.steps"))
    }

    /// Nothing is refused or undone because this could not be written.
    pub(crate) fn begin(&self, id: i64, step: &str) {
        let noted = || -> io::Result<()> {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(io::Error::other)?;
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.steps_file(id))?
                .write_all(format!("{step} {}\n", now.as_secs()).as_bytes())
        };
        if let Err(e) = noted() {
            eprintln!("step {step} of job {id} not noted: {e}");
        }
    }

    /// The step under way turns out to be another one.
    fn rename(&self, id: i64, step: &str) {
        let file = self.steps_file(id);
        let mut steps = self.steps(id);
        if let Some(last) = steps.last_mut() {
            last.0 = step.into();
        }
        let text: String = steps
            .iter()
            .map(|(step, at)| format!("{step} {at}\n"))
            .collect();
        if let Err(e) = fs::write(file, text) {
            eprintln!("step {step} of job {id} not noted: {e}");
        }
    }

    pub(crate) fn steps(&self, id: i64) -> Vec<(String, i64)> {
        fs::read_to_string(self.steps_file(id))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| {
                let (step, at) = line.split_once(' ')?;
                Some((step.into(), at.parse().ok()?))
            })
            .collect()
    }
}

/// Looks for what a build says of where it is, in what it wrote since last time.
pub(crate) struct Marks<'a> {
    publisher: &'a Publisher,
    id: i64,
    read: Cell<u64>,
    installs: Cell<bool>,
    is_done: Cell<bool>,
}

impl<'a> Marks<'a> {
    pub(crate) fn new(publisher: &'a Publisher, id: i64) -> Self {
        Self {
            publisher,
            id,
            read: Cell::new(0),
            installs: Cell::new(false),
            is_done: Cell::new(false),
        }
    }

    pub(crate) fn look(&self) {
        if self.is_done.get() {
            return;
        }
        let mut new = Vec::new();
        let read = File::open(self.publisher.log(self.id)).and_then(|mut log| {
            log.seek(SeekFrom::Start(self.read.get()))?;
            log.read_to_end(&mut new)
        });
        // A line still being written is looked at the next time.
        let Some(whole) = new.iter().rposition(|b| *b == b'\n').map(|at| at + 1) else {
            return;
        };
        if read.is_err() {
            return;
        }
        self.read.set(self.read.get() + whole as u64);
        for line in new[..whole].split(|b| *b == b'\n') {
            if line == INSTALLS.as_bytes() && !self.installs.replace(true) {
                self.publisher.rename(self.id, INSTALL);
            } else if line == BUILDS.as_bytes() && self.installs.get() {
                self.publisher.begin(self.id, BUILD);
                return self.is_done.set(true);
            }
        }
    }
}
