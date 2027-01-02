//! The queue and what happens to each job. One publication at a time.

use crate::{
    access::Access,
    artifact, build,
    check::{self, Served},
    config::{Config, Previews, Secrets},
    digest,
    events::Event,
    progress::{self, Marks},
    pushed, Outcome,
};
use nidril_core::{
    job::{JobState, Observation},
    Revision,
};
use nidril_static::Policy;
use nidril_store::{Job, Store};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, path::PathBuf};

/// Written into every release, so that the server can be asked which it serves.
pub const RELEASE_FILE: &str = "nidril-release.txt";
const SHORTEST_SECRET: usize = 16;
const TARGET: &str = "site";

pub struct Publisher {
    pub(crate) config: Config,
    pub(crate) secrets: Secrets,
}

/// The same as for the event this job comes from.
fn is_live(job: &Job) -> bool {
    let kind = job.action.split(' ').next().unwrap_or_default();
    matches!(kind, "git" | "content" | "promote" | "adopt" | "advance")
}

impl Publisher {
    pub fn new(config: Config, secrets: Secrets) -> Outcome<Self> {
        fs::create_dir_all(&config.state)?;
        Ok(Self { config, secrets })
    }

    pub(crate) fn store(&self) -> Outcome<Store> {
        Ok(Store::open(&self.config.state.join("publish.db"))?)
    }

    pub(crate) fn log(&self, id: i64) -> PathBuf {
        self.config.state.join(format!("job-{id}.log"))
    }

    /// Queue an authentic event. Returns the job and whether it is new.
    pub fn accept(&self, event: &Event) -> Outcome<(i64, bool)> {
        self.accept_by(event, "local")
    }

    /// The same, remembering who asked.
    pub fn accept_by(&self, event: &Event, initiator: &str) -> Outcome<(i64, bool)> {
        let key = event.key();
        let mut store = self.store()?;
        let submission = store.submit_by(TARGET, &key, &key, initiator)?;
        let mut job = submission.job;
        if let Some(freeze) = self.freeze_on(event)?.filter(|_| submission.created) {
            // Kept in the list, with its reason, to be tried again later.
            store.set_output(job.id, &freeze.refusal())?;
            store.advance(job.id, JobState::Failed)?;
            return Ok((job.id, true));
        }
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

    /// Stop a build, or take it out of the queue. Once built, a release is not
    /// stopped half way: it is checked, then kept or undone as usual.
    pub fn halt(&self, id: i64) -> Outcome<JobState> {
        let mut store = self.store()?;
        if !Self::is_build(&store.job(id)?) {
            return Err("this is not a publication".into());
        }
        Ok(store.request_cancel(id)?.state)
    }

    /// Ask again for a publication that failed or was stopped.
    pub fn retry(&self, id: i64) -> Outcome<i64> {
        let mut store = self.store()?;
        let job = store.job(id)?;
        if !matches!(job.state, JobState::Failed | JobState::Cancelled) {
            return Err("only a failed or stopped publication can be tried again".into());
        }
        if let Some(freeze) = self.frozen()?.filter(|_| is_live(&job)) {
            return Err(freeze.refusal().into());
        }
        let key = format!("{} retry {id}", job.action);
        let new = store
            .submit_by(TARGET, &key, &job.action, &job.author)?
            .job
            .id;
        for next in [JobState::Planned, JobState::Queued] {
            let state = store.job(new)?.state;
            if state.advance(next).is_ok() {
                store.advance(new, next)?;
            }
        }
        Ok(new)
    }

    /// Run the oldest queued publication, unless one is still in doubt.
    pub fn run_next(&self) -> Outcome<Option<i64>> {
        let mut store = self.store()?;
        let doubt = store
            .jobs(usize::MAX)?
            .iter()
            .any(|job| matches!(job.state, JobState::Running | JobState::Unknown));
        if doubt {
            return Ok(None);
        }
        let Some(job) = store.next_queued(TARGET)? else {
            return Ok(None);
        };
        store.advance(job.id, JobState::Running)?;
        let (state, report) = match self.publish(&mut store, &job) {
            Ok(report) => (JobState::Succeeded, report),
            Err(e) => {
                // What was built stays in the report, above what went wrong.
                let done = store.output(job.id)?.unwrap_or_default();
                let state = if e.is::<build::Halted>() {
                    JobState::Cancelled
                } else {
                    JobState::Failed
                };
                (state, format!("{done}\n{e}").trim().to_string())
            }
        };
        store.set_output(job.id, &report)?;
        store.advance(job.id, state)?;
        self.answer_push(&job, state, &report)?;
        Ok(Some(job.id))
    }

    /// The commit of the latest publication that worked.
    fn live_commit(&self, store: &Store) -> Outcome<Option<Revision>> {
        let mut jobs = store.jobs(usize::MAX)?;
        jobs.sort_by_key(|job| std::cmp::Reverse(job.id));
        for job in jobs {
            if job.state == JobState::Succeeded {
                let report = store.output(job.id)?.unwrap_or_default();
                // A promoted release says nothing of the repository.
                if let Some(commit) = field(&report, "commit=") {
                    return Ok(Some(commit));
                }
            }
        }
        Ok(None)
    }

    /// The same, or the one visitors are being moved to.
    pub(crate) fn served_commit(&self, store: &Store) -> Outcome<Option<Revision>> {
        match self.staged_commit() {
            Some(commit) => Ok(Some(commit)),
            None => self.live_commit(store),
        }
    }

    fn publish(&self, store: &mut Store, job: &Job) -> Outcome<String> {
        let (kind, value) = job.action.split_once(' ').ok_or("unknown job")?;
        // It waited its turn while someone froze what goes live.
        if let Some(freeze) = self.frozen()?.filter(|_| is_live(job)) {
            return Err(freeze.refusal().into());
        }
        if kind == "promote" {
            return self.promotion(store, job, &value.parse()?);
        }
        if kind == "adopt" {
            return self.adopt(store, job, value);
        }
        if kind == "advance" {
            let (from, release) = value.split_once(' ').ok_or("unknown job")?;
            return self.advance(store, job, &release.parse()?, from.parse()?);
        }
        if kind == "abandon" {
            return self.abandon(&value.parse()?);
        }
        if kind == "expire" {
            let (_, name) = value.split_once(' ').ok_or("unknown job")?;
            return self.take_away(name);
        }
        if kind == "preview" || kind == "close" {
            let (value, branch) = value.split_once(' ').ok_or("unknown job")?;
            return match kind {
                "preview" => self.preview(store, job, branch, &value.parse()?),
                _ => self.close(branch),
            };
        }
        let commit = match kind {
            "git" => Some(value.parse::<Revision>()?),
            "content" => None,
            _ => return Err("unknown job".into()),
        };
        self.begin(job.id, progress::FETCH);
        let tree = self.config.state.join("tree");
        let live = self.served_commit(store)?;
        let commit = build::checkout(&self.config, &tree, commit.as_ref(), live.as_ref())?;
        // Merged as it was after its preview was put online: it is there.
        let current = nidril_static::status(&self.config.root)?.current;
        if kind == "git" && current.as_ref() == Some(&commit) {
            return Ok(format!(
                "commit={commit}\nskipped=this commit is online already"
            ));
        }
        if let Some(live) = live.as_ref().filter(|_| kind == "git") {
            if !build::touched(&self.config, &tree, live, &commit) {
                return Ok(format!(
                    "commit={commit}\nskipped=nothing changed under the watched paths"
                ));
            }
        }
        // The same commit published again for new content is another release.
        let release: Revision = match kind {
            "git" => commit.clone(),
            _ => digest(format!("{commit} {value}").as_bytes()).parse()?,
        };
        self.release(store, job, &tree, &commit, &release, "")
    }

    /// A branch, built without any build secret and served beside the live site.
    fn preview(
        &self,
        store: &mut Store,
        job: &Job,
        branch: &str,
        commit: &Revision,
    ) -> Outcome<String> {
        let previews = self.config.previews.as_ref().ok_or("previews are off")?;
        let name = preview_name(branch);
        let root = previews.root.join(&name);
        if !root.exists() {
            let taken = fs::read_dir(&previews.root)?.count();
            if taken >= previews.max {
                return Err("too many previews: delete a branch first".into());
            }
            fs::create_dir(&root)?;
        }
        let publisher = Publisher {
            config: self.config.preview(previews, branch, &name),
            secrets: Secrets {
                webhook: self.secrets.webhook.clone(),
                cms: self.secrets.cms.clone(),
                refresh: None,
                build: Default::default(),
                public: self.secrets.public.clone(),
            },
        };
        self.begin(job.id, progress::FETCH);
        let tree = self.config.state.join("tree");
        // A branch under review may be rewritten: nothing is too old.
        let commit = build::checkout(&publisher.config, &tree, Some(commit), None)?;
        // The keys differ from the live site's, which recovery reads.
        let report = publisher.release(store, job, &tree, &commit, &commit, "preview_");
        if report.is_err() && nidril_static::status(&root)?.current.is_none() {
            // Nothing of it ever worked: its place goes to another branch.
            self.stop(previews, &name)?;
            fs::remove_dir_all(&root)?;
        }
        Ok(format!("preview={name}\n{}", report?))
    }

    /// Take the preview of a deleted branch away.
    fn close(&self, branch: &str) -> Outcome<String> {
        self.take_away(&preview_name(branch))
    }

    /// Ask for the removal of the previews that no push renewed for too long.
    pub fn expire(&self) -> Outcome<()> {
        let Some(previews) = &self.config.previews else {
            return Ok(());
        };
        let now = SystemTime::now();
        let hour = now.duration_since(UNIX_EPOCH)?.as_secs() / 3600;
        let life = Duration::from_secs(previews.days * 24 * 3600);
        for entry in fs::read_dir(&previews.root)? {
            let entry = entry?;
            // The link moves with each release. Without one, nothing was shown.
            let renewed = fs::symlink_metadata(entry.path().join("current"))
                .or_else(|_| entry.metadata())?
                .modified()?;
            let Ok(preview) = entry.file_name().into_string() else {
                continue;
            };
            if now.duration_since(renewed).is_ok_and(|age| age > life) {
                let event = Event::Expired {
                    preview,
                    seed: hour,
                };
                self.accept_by(&event, "expiry")?;
            }
        }
        Ok(())
    }

    fn take_away(&self, name: &str) -> Outcome<String> {
        let previews = self.config.previews.as_ref().ok_or("previews are off")?;
        Access::new(&self.config).forget(name)?;
        self.stop(previews, name)?;
        match fs::remove_dir_all(previews.root.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(format!("preview={name}\nremoved")),
        }
    }

    fn stop(&self, previews: &Previews, name: &str) -> Outcome<()> {
        let words = previews.command("stop", name);
        let Some((program, words)) = words.split_first() else {
            return Ok(());
        };
        let mut command = Command::new(program);
        command.args(words).stdin(Stdio::null());
        let limit = Duration::from_secs(self.config.start_seconds.max(1));
        match build::bounded(&mut command, limit) {
            Ok(Some(status)) if status.success() => Ok(()),
            _ => Err("the preview was not stopped".into()),
        }
    }

    /// Build the checked out tree, seal it and serve it.
    fn release(
        &self,
        store: &mut Store,
        job: &Job,
        tree: &std::path::Path,
        commit: &Revision,
        release: &Revision,
        prefix: &str,
    ) -> Outcome<String> {
        let marks = Marks::new(self, job.id);
        let is_halted = || {
            marks.look();
            store.cancel_requested(job.id).unwrap_or(false)
        };
        self.begin(job.id, progress::BUILD);
        // Read first: once built, what git runs there is up to the code.
        let state = pushed::state(tree, job).map(|state| format!("\nstate={state}"));
        let output = build::run(
            &self.config,
            &self.secrets,
            tree,
            &self.log(job.id),
            &is_halted,
        );
        marks.look();
        let output = output?;
        self.begin(job.id, progress::CHECK);
        let marker = output.join(RELEASE_FILE);
        // Never write through a link the build may have left there.
        let _ = fs::remove_file(&marker);
        fs::write(&marker, format!("{release}\n"))?;
        // A release must hold a page; an application has none of its own, and
        // it is the application that is served, not this directory.
        let page = output.join("index.html");
        if !self.config.restart.is_empty() && !page.exists() {
            fs::write(&page, format!("{release}\n"))?;
        }
        let sealed = self.seal(&output)?;
        let provenance = format!(
            "{prefix}release={release}\n{prefix}commit={commit}\nsha256={sealed}\nrepository={}\nbuild={}\ninitiator={}{}",
            self.config.repository,
            self.recipe()?,
            job.author,
            state.unwrap_or_default(),
        );
        self.put_online(store, job, &output, release, provenance)
    }

    /// The digest of what a build is given and runs.
    pub(crate) fn recipe(&self) -> Outcome<String> {
        // Names of secrets, never their values.
        let how = serde_json::to_string(&(
            &self.config.build,
            &self.config.script,
            &self.config.directory,
            &self.config.output,
            &self.config.environment,
            &self.config.secret_environment,
        ))?;
        // They are in the pages: another value makes another release.
        let how = match self.secrets.public.is_empty() {
            true => how,
            false => how + &serde_json::to_string(&self.secrets.public)?,
        };
        Ok(digest(how.as_bytes()))
    }

    /// Serve a sealed artifact: to some of the visitors first if it goes by steps.
    pub(crate) fn put_online(
        &self,
        store: &mut Store,
        job: &Job,
        artifact: &std::path::Path,
        release: &Revision,
        provenance: String,
    ) -> Outcome<String> {
        self.prepare(job.id, artifact, release)?;
        if self.is_staged(release)? {
            self.begin(job.id, progress::SWITCH);
            return self.roll_out(store, job, artifact, release, &provenance);
        }
        // Kept before activating: a restart needs to know what was being done.
        store.set_output(job.id, &provenance)?;
        self.begin(job.id, progress::SWITCH);
        self.activate(artifact, release)?;
        Ok(self.follow(job.id, provenance))
    }

    /// Publish a release of another environment as it is: nothing is built.
    fn promotion(&self, store: &mut Store, job: &Job, release: &Revision) -> Outcome<String> {
        let from = self
            .config
            .promote_from
            .as_ref()
            .ok_or("no environment to promote from")?;
        let artifact = from.join("releases").join(release.as_str());
        let sealed = self.seal(&artifact)?;
        let provenance = format!(
            "release={release}\nsha256={sealed}\npromoted_from={}\ninitiator={}",
            from.display(),
            job.author,
        );
        self.put_online(store, job, &artifact, release, provenance)
    }

    /// The digest of an artifact, refused if it holds a secret.
    pub(crate) fn seal(&self, artifact: &std::path::Path) -> Outcome<String> {
        let mut secrets = vec![self.secrets.webhook.as_slice()];
        secrets.extend(self.secrets.cms.as_deref());
        secrets.extend(self.secrets.refresh.as_deref());
        // A short word is found anywhere: it says nothing of a leak.
        let long = |value: &&[u8]| value.len() >= SHORTEST_SECRET;
        secrets.extend(
            self.secrets
                .build
                .values()
                .map(String::as_bytes)
                .filter(long),
        );
        artifact::seal(
            artifact,
            &self.config.exclude,
            &secrets,
            !self.config.restart.is_empty(),
        )
    }

    pub(crate) fn activate(&self, artifact: &std::path::Path, release: &Revision) -> Outcome<()> {
        let done = self.take_over(release, || self.replace(artifact, release));
        // Whatever became of it, pages may have been made by this release.
        if let Err(e) = self.renew_copies() {
            eprintln!("copies of pages not left behind yet: {e}");
        }
        done
    }

    pub(crate) fn policy(&self) -> Outcome<Policy> {
        let policy = Policy::excluding(self.config.exclude.clone())?;
        Ok(if self.config.restart.is_empty() {
            policy
        } else {
            policy.application()
        })
    }

    fn replace(&self, artifact: &std::path::Path, release: &Revision) -> Outcome<()> {
        let policy = self.policy()?;
        if let Err(e) = nidril_static::deploy(&self.config.root, artifact, release, &policy) {
            // It may have failed after switching: what is live is still checked.
            if nidril_static::status(&self.config.root)?.current.as_ref() == Some(release) {
                self.verify(release)?;
            }
            return Err(format!("the release was not deployed: {e}").into());
        }
        self.verify(release)
            .map_err(|e| format!("the release was not verified: {e}"))?;
        // A published site is a success even if tidying up is not.
        if let Err(e) = nidril_static::prune(&self.config.root, self.config.keep_releases) {
            eprintln!("old releases not removed: {e}");
        }
        Ok(())
    }

    /// Run the liveness probes. Nothing is changed, whatever they say.
    pub fn alive(&self) -> Outcome<()> {
        match check::failing(&self.config, &self.config.liveness) {
            None => Ok(()),
            Some(probe) => Err(format!("liveness probe {probe} failed").into()),
        }
    }

    /// Every publication asked for, oldest first.
    pub fn history(&self) -> Outcome<Vec<(i64, JobState, String)>> {
        let store = self.store()?;
        let mut jobs = store.jobs(usize::MAX)?;
        jobs.sort_by_key(|job| job.id);
        jobs.into_iter()
            .map(|job| {
                let report = store.output(job.id)?.unwrap_or_default();
                Ok((job.id, job.state, report))
            })
            .collect()
    }

    /// Ask the server, or restart the application, and say what is wrong.
    fn answers(&self, release: &Revision) -> Result<(), String> {
        let unready = |probe| format!("readiness probe {probe} failed");
        if self.config.restart.is_empty() {
            if check::serves(&self.config, release.as_str()) != check::Served::Release {
                return Err("the release was not served".into());
            }
            return check::failing(&self.config, &self.config.readiness)
                .map_or(Ok(()), |probe| Err(unready(probe)));
        }
        self.restart()?;
        let limit = Duration::from_secs(self.config.start_seconds);
        let started = Instant::now();
        loop {
            let Some(probe) = check::failing(&self.config, &self.config.readiness) else {
                return Ok(());
            };
            if started.elapsed() >= limit {
                return Err(unready(probe));
            }
            thread::sleep(Duration::from_millis(500));
        }
    }

    fn restart(&self) -> Result<(), String> {
        let mut command = Command::new(&self.config.restart[0]);
        command.args(&self.config.restart[1..]).stdin(Stdio::null());
        let limit = Duration::from_secs(self.config.start_seconds.max(1));
        match build::bounded(&mut command, limit) {
            Ok(Some(status)) if status.success() => Ok(()),
            _ => Err("the application was not restarted".into()),
        }
    }

    /// Roll back unless the new release really answers.
    fn verify(&self, release: &Revision) -> Outcome<()> {
        let Err(why) = self.answers(release) else {
            return Ok(());
        };
        if self.config.manual_rollback {
            return Err(format!("{why}; it is left for an operator").into());
        }
        if nidril_static::status(&self.config.root)?.previous.is_none() {
            nidril_static::withdraw(&self.config.root, release)?;
            return Err(format!("{why}; the first release is withdrawn").into());
        }
        let restored = nidril_static::rollback_from(&self.config.root, release)
            .map_err(|e| format!("the release is not served, and cannot be undone: {e}"))?;
        let old = restored.current.ok_or("no release left")?;
        if self.answers(&old).is_ok() {
            Err(format!("{why}; {old} is back and verified").into())
        } else {
            Err(format!("{why}; {old} is back but NOT verified").into())
        }
    }

    /// Look at what is live instead of running anything again. Only the thread
    /// that publishes may call this.
    pub fn recover(&self) -> Outcome<usize> {
        let mut store = self.store()?;
        store.recover()?;
        let mut settled = 0;
        for job in store.jobs(usize::MAX)? {
            if job.state != JobState::Unknown {
                continue;
            }
            let report = store.output(job.id)?.unwrap_or_default();
            let release: Option<Revision> = field(&report, "release=");
            let live = nidril_static::status(&self.config.root)?.current;
            let observed = match release {
                Some(release) if live.as_ref() == Some(&release) => {
                    if !self.config.restart.is_empty() {
                        match self.verify(&release) {
                            Ok(()) => Observation::Applied,
                            Err(e) => {
                                store.set_output(job.id, &format!("{report}\n{e}"))?;
                                Observation::NotApplied
                            }
                        }
                    } else {
                        match check::serves(&self.config, release.as_str()) {
                            // A server not started yet says nothing: wait for it.
                            Served::Unreachable => continue,
                            Served::Release => Observation::Applied,
                            Served::Other => {
                                if let Err(e) = self.verify(&release) {
                                    store.set_output(job.id, &format!("{report}\n{e}"))?;
                                    Observation::NotApplied
                                } else {
                                    Observation::Applied
                                }
                            }
                        }
                    }
                }
                _ if self.is_rolled_out(&report) => Observation::Applied,
                _ => Observation::NotApplied,
            };
            store.reconcile(job.id, observed)?;
            settled += 1;
        }
        Ok(settled)
    }
}

/// A branch as a host name; a digest keeps "a/b" and "a-b" apart.
pub(crate) fn preview_name(branch: &str) -> String {
    let plain: String = branch
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
            _ => '-',
        })
        .take(30)
        .collect();
    let plain = plain.trim_matches('-');
    if plain == branch {
        return plain.into();
    }
    format!("{plain}-{}", &digest(branch.as_bytes())[..6])
}

pub(crate) fn field(report: &str, name: &str) -> Option<Revision> {
    report
        .lines()
        .find_map(|line| line.strip_prefix(name))
        .and_then(|value| value.parse().ok())
}
