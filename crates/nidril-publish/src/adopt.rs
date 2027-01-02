//! What a preview shows, put online as it is: the same commit, the same bytes,
//! and nothing built again. Whoever asks names both, and the preview must still
//! hold them.

use crate::{
    build,
    config::Previews,
    pipeline::{field, preview_name, Publisher},
    stages::put,
    Event, Outcome,
};
use nidril_core::{job::JobState, Revision};
use nidril_store::{Job, Store};
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Read by the executor, beside the requests of the console.
const TOLD: &str = "previews";
const DIGEST: usize = 64;
const MOVED: &str = "the preview no longer holds what was approved: look at it again";

/// The latest build of a preview that worked.
struct Shown {
    branch: String,
    commit: Revision,
    sealed: Revision,
    recipe: Option<Revision>,
    /// Nothing newer was asked of its branch.
    is_latest: bool,
}

/// Why what a preview holds cannot go online without being built again.
#[derive(Clone, Copy)]
enum Unfit {
    Moved,
    Online,
    Apart,
    Variables,
    Settings,
}

impl Unfit {
    fn word(self) -> &'static str {
        match self {
            Self::Moved => "moved",
            Self::Online => "online",
            Self::Apart => "apart",
            Self::Variables => "variables",
            Self::Settings => "settings",
        }
    }

    fn refusal(self) -> &'static str {
        match self {
            Self::Moved => MOVED,
            Self::Online => "this commit is online already",
            Self::Apart => "its previews are not built like what is online: publish its branch instead",
            Self::Variables => "the build of production receives variables that no preview has: publish its branch instead",
            Self::Settings => "the settings or the public variables of the build changed since this preview was built: build it again",
        }
    }
}

fn is_digest(sealed: &Revision) -> bool {
    sealed.as_str().len() == DIGEST
}

impl Publisher {
    fn shown(store: &Store, name: &str) -> Outcome<Option<Shown>> {
        let mut jobs = store.jobs(usize::MAX)?;
        jobs.sort_by_key(|job| std::cmp::Reverse(job.id));
        let mut is_latest = true;
        for job in jobs {
            let Some((commit, branch)) = job
                .action
                .strip_prefix("preview ")
                .and_then(|value| value.split_once(' '))
                .filter(|(_, branch)| preview_name(branch) == name)
            else {
                continue;
            };
            if job.state != JobState::Succeeded {
                is_latest = false;
                continue;
            }
            let report = store.output(job.id)?.unwrap_or_default();
            let Some(sealed) = field(&report, "sha256=").filter(is_digest) else {
                return Ok(None);
            };
            return Ok(Some(Shown {
                branch: branch.into(),
                commit: commit.parse()?,
                sealed,
                recipe: field(&report, "build="),
                is_latest,
            }));
        }
        Ok(None)
    }

    fn unfit(&self, previews: &Previews, name: &str, shown: &Shown) -> Outcome<Option<Unfit>> {
        let held = nidril_static::status(&previews.root.join(name))?.current;
        if !shown.is_latest || held.as_ref() != Some(&shown.commit) {
            return Ok(Some(Unfit::Moved));
        }
        let live = nidril_static::status(&self.config.root)?.current;
        if live.as_ref() == Some(&shown.commit) {
            return Ok(Some(Unfit::Online));
        }
        if !previews.build.is_empty() {
            return Ok(Some(Unfit::Apart));
        }
        if !self.secrets.build.is_empty() {
            return Ok(Some(Unfit::Variables));
        }
        let is_same = shown.recipe.as_ref() == Some(&self.recipe()?.parse()?);
        Ok((!is_same).then_some(Unfit::Settings))
    }

    /// The preview that was approved, if it still is what it was.
    fn approved(
        &self,
        store: &Store,
        name: &str,
        commit: &Revision,
        sealed: &Revision,
    ) -> Outcome<(&Previews, Shown)> {
        let previews = self.config.previews.as_ref().ok_or("previews are off")?;
        let shown = Self::shown(store, name)?.ok_or("there is no such preview")?;
        if shown.commit != *commit || shown.sealed != *sealed {
            return Err(MOVED.into());
        }
        match self.unfit(previews, name, &shown)? {
            Some(unfit) => Err(unfit.refusal().into()),
            None => Ok((previews, shown)),
        }
    }

    /// Ask for what a preview shows to go online.
    pub fn order_adoption(
        &self,
        preview: &str,
        commit: &Revision,
        sealed: &Revision,
        initiator: &str,
    ) -> Outcome<i64> {
        if let Some(refusal) = self.refused("adopt")? {
            return Err(refusal.into());
        }
        self.approved(&self.store()?, preview, commit, sealed)?;
        let event = Event::Adopt {
            preview: preview.into(),
            commit: commit.clone(),
            sealed: sealed.clone(),
            seed: SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
        };
        Ok(self.accept_by(&event, initiator)?.0)
    }

    /// Everything is looked at again: it waited its turn, and a branch moves.
    pub(crate) fn adopt(&self, store: &mut Store, job: &Job, value: &str) -> Outcome<String> {
        let words: Vec<&str> = value.split(' ').collect();
        let [_, commit, sealed, name] = words.as_slice() else {
            return Err("unknown job".into());
        };
        let (commit, sealed): (Revision, Revision) = (commit.parse()?, sealed.parse()?);
        let (previews, shown) = self.approved(store, name, &commit, &sealed)?;
        let config = self.config.preview(previews, &shown.branch, name);
        let tree = self.config.state.join("tree");
        if let Some(live) = self.served_commit(store)? {
            if build::is_behind(&self.config, &tree, &commit, &live)? {
                return Err("this commit is older than what is live".into());
            }
        }
        if build::checkout(&config, &tree, None, None)? != commit {
            return Err("its branch has moved since: look at its preview again".into());
        }
        let artifact = previews
            .root
            .join(name)
            .join("releases")
            .join(commit.as_str());
        if self.seal(&artifact)? != sealed.as_str() {
            return Err(MOVED.into());
        }
        let provenance = format!(
            "release={commit}\ncommit={commit}\nsha256={sealed}\nrepository={}\nbuild={}\npreview={name}\ninitiator={}",
            self.config.repository,
            self.recipe()?,
            job.author,
        );
        self.put_online(store, job, &artifact, &commit, provenance)
    }

    /// Leave what each preview holds, and whether it may go online as it is,
    /// where the console reads it.
    pub(crate) fn tell_previews(&self, desk: &Path) -> Outcome<()> {
        let Some(previews) = &self.config.previews else {
            return Ok(());
        };
        let store = self.store()?;
        let mut lines = Vec::new();
        for entry in fs::read_dir(&previews.root)? {
            let Ok(name) = entry?.file_name().into_string() else {
                continue;
            };
            let Some(shown) = Self::shown(&store, &name)? else {
                continue;
            };
            let word = self
                .unfit(previews, &name, &shown)?
                .map_or("ready", Unfit::word);
            lines.push(format!("{name} {} {} {word}\n", shown.commit, shown.sealed));
        }
        lines.sort();
        put(&desk.join(TOLD), &lines.concat())
    }
}
