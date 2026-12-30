//! The queue and what happens to each job. One publication at a time.

use crate::{
    artifact, build, check,
    config::{Config, Secrets},
    digest,
    events::Event,
    Outcome,
};
use nidril_core::{
    job::{JobState, Observation},
    Revision,
};
use nidril_static::Policy;
use nidril_store::{Job, Store};
use std::{fs, path::PathBuf};

/// Written into every release, so that the server can be asked which it serves.
pub const RELEASE_FILE: &str = "nidril-release.txt";
const TARGET: &str = "site";

pub struct Publisher {
    pub(crate) config: Config,
    pub(crate) secrets: Secrets,
}

impl Publisher {
    pub fn new(config: Config, secrets: Secrets) -> Outcome<Self> {
        fs::create_dir_all(&config.state)?;
        Ok(Self { config, secrets })
    }

    fn store(&self) -> Outcome<Store> {
        Ok(Store::open(&self.config.state.join("publish.db"))?)
    }

    fn log(&self, id: i64) -> PathBuf {
        self.config.state.join(format!("job-{id}.log"))
    }

    /// Queue an authentic event. Returns the job and whether it is new.
    pub fn accept(&self, event: &Event) -> Outcome<(i64, bool)> {
        let key = event.key();
        let mut store = self.store()?;
        let submission = store.submit_action(TARGET, &key, &key)?;
        let mut job = submission.job;
        for next in [JobState::Planned, JobState::Queued] {
            if matches!(
                (job.state, next),
                (JobState::Requested, JobState::Planned) | (JobState::Planned, JobState::Queued)
            ) {
                job = store.advance(job.id, next)?;
            }
        }
        Ok((job.id, submission.created))
    }

    pub fn job(&self, id: i64) -> Outcome<(JobState, String)> {
        let store = self.store()?;
        let job = store.job(id)?;
        Ok((job.state, store.output(id)?.unwrap_or_default()))
    }

    /// Run the oldest queued publication, if any.
    pub fn run_next(&self) -> Outcome<Option<i64>> {
        let mut store = self.store()?;
        let Some(job) = store.next_queued(TARGET)? else {
            return Ok(None);
        };
        store.advance(job.id, JobState::Running)?;
        let (state, report) = match self.publish(&mut store, &job) {
            Ok(report) => (JobState::Succeeded, report),
            Err(e) => (JobState::Failed, e.to_string()),
        };
        store.set_output(job.id, &report)?;
        store.advance(job.id, state)?;
        Ok(Some(job.id))
    }

    fn publish(&self, store: &mut Store, job: &Job) -> Outcome<String> {
        let (kind, value) = job.action.split_once(' ').ok_or("unknown job")?;
        let commit = match kind {
            "git" => Some(value.parse::<Revision>()?),
            "content" => None,
            _ => return Err("unknown job".into()),
        };
        let tree = self.config.state.join("tree");
        let commit = build::checkout(&self.config, &tree, commit.as_ref())?;
        // The same commit published again for new content is another release.
        let release: Revision = match kind {
            "git" => commit.clone(),
            _ => digest(format!("{commit} {value}").as_bytes()).parse()?,
        };
        let output = build::run(&self.config, &tree, &self.log(job.id))?;
        let marker = output.join(RELEASE_FILE);
        // Never write through a link the build may have left there.
        let _ = fs::remove_file(&marker);
        fs::write(&marker, format!("{release}\n"))?;
        let mut secrets = vec![self.secrets.webhook.as_slice()];
        secrets.extend(self.secrets.cms.as_deref());
        let policy = Policy::excluding(self.config.exclude.clone())?;
        let sealed = artifact::seal(&output, &secrets)?;
        let provenance = format!("release={release}\ncommit={commit}\nsha256={sealed}");
        // Kept before activating: a restart needs to know what was being done.
        store.set_output(job.id, &provenance)?;
        nidril_static::deploy(&self.config.root, &output, &release, &policy)?;
        self.verify(&release)?;
        Ok(provenance)
    }

    /// Roll back unless the server really serves the new release.
    fn verify(&self, release: &Revision) -> Outcome<()> {
        if check::serves(&self.config, release.as_str()) {
            return Ok(());
        }
        let restored = nidril_static::rollback_from(&self.config.root, release)
            .map_err(|e| format!("the release is not served, and cannot be undone: {e}"))?;
        let old = restored.current.ok_or("no release left")?;
        if check::serves(&self.config, old.as_str()) {
            Err(format!("the release was not served; {old} is back and verified").into())
        } else {
            Err(format!("the release was not served; {old} is back but NOT verified").into())
        }
    }

    /// After a crash, look at what is live instead of running anything again.
    pub fn recover(&self) -> Outcome<usize> {
        let mut store = self.store()?;
        store.recover()?;
        let mut settled = 0;
        for job in store.jobs(usize::MAX)? {
            if job.state != JobState::Unknown {
                continue;
            }
            let provenance = store.output(job.id)?.unwrap_or_default();
            let release = provenance
                .lines()
                .find_map(|l| l.strip_prefix("release="))
                .and_then(|r| r.parse::<Revision>().ok());
            let live = nidril_static::status(&self.config.root)?.current;
            let observed = match release {
                Some(release) if live.as_ref() == Some(&release) => {
                    match self.verify(&release) {
                        Ok(()) => Observation::Applied,
                        Err(_) => Observation::NotApplied,
                    }
                }
                _ => Observation::NotApplied,
            };
            store.reconcile(job.id, observed)?;
            settled += 1;
        }
        Ok(settled)
    }
}
