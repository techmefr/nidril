//! What a release needs done around its publication: a migration before it is
//! served, from the release to come while the live one still answers, and a
//! cache to warm after, from the live one.

use crate::{build, builds::tail, pipeline::Publisher, progress, stages::clear, Outcome};
use nidril_core::Revision;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

/// What runs it stops it in time: this is only for when it does not.
const BEYOND: Duration = Duration::from_secs(30);

impl Publisher {
    pub(crate) fn prepare(&self, id: i64, artifact: &Path, release: &Revision) -> Outcome<()> {
        let Some(before) = &self.config.before else {
            return Ok(());
        };
        self.begin(id, progress::BEFORE);
        clear(&before.root)?;
        fs::create_dir(&before.root)?;
        nidril_static::deploy(&before.root, artifact, release, &self.policy()?)?;
        let is_done = self.task(id, "before", &before.run, &before.log, before.seconds);
        clear(&before.root)?;
        match is_done? {
            true => Ok(()),
            false => Err("the task before the release failed: nothing was replaced".into()),
        }
    }

    /// The release is served already: a failure is told, and undoes nothing.
    pub(crate) fn follow(&self, id: i64, report: String) -> String {
        let Some(after) = &self.config.after else {
            return report;
        };
        self.begin(id, progress::AFTER);
        let word = match self.task(id, "after", &after.run, &after.log, after.seconds) {
            Ok(true) => "done",
            Ok(false) => "failed",
            Err(e) => {
                eprintln!("the task after the release was not run: {e}");
                "failed"
            }
        };
        format!("{report}\nafter={word}")
    }

    /// Run one, and add what it said to the journal of the publication.
    fn task(&self, id: i64, when: &str, run: &[String], log: &Path, seconds: u64) -> Outcome<bool> {
        let (program, words) = run.split_first().ok_or("no task to run")?;
        let mut command = Command::new(program);
        command.args(words).stdin(Stdio::null());
        let ended = build::bounded(&mut command, Duration::from_secs(seconds) + BEYOND);
        let told = tail(log)?;
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log(id))?
            .write_all(format!("\n-- {when} the release --\n{told}").as_bytes())?;
        Ok(matches!(ended, Ok(Some(status)) if status.success()))
    }
}
