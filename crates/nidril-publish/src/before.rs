//! What a release needs done before it is served, a migration most of the time.
//! It runs from the release to come, while the live one still answers.

use crate::{build, builds::tail, pipeline::Publisher, stages::clear, Outcome};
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
        let (program, words) = before.run.split_first().ok_or("nothing to run before")?;
        clear(&before.root)?;
        fs::create_dir(&before.root)?;
        nidril_static::deploy(&before.root, artifact, release, &self.policy()?)?;
        let mut command = Command::new(program);
        command.args(words).stdin(Stdio::null());
        let limit = Duration::from_secs(before.seconds) + BEYOND;
        let ended = build::bounded(&mut command, limit);
        let told = tail(&before.log)?;
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log(id))?
            .write_all(format!("\n-- before the release --\n{told}").as_bytes())?;
        clear(&before.root)?;
        match ended {
            Ok(Some(status)) if status.success() => Ok(()),
            _ => Err("the task before the release failed: nothing was replaced".into()),
        }
    }
}
