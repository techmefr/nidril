//! What projects, environments and services are called, and how many
//! applications a place may have. Everything else names them by identifiers
//! that never change: a new name breaks no rule, no job and no secret.

use super::{
    api::{object, Failure},
    boards::{is_plain, is_slug},
    held, now, Caller, Controller, ControllerError,
};
use nidril_core::{
    access::{decide, Rule, Verb},
    job::{JobState, Observation},
};
use nidril_exec::{Action, Change, APPLICATIONS};
use nidril_store::{Decision, Job, Place, Store, StoreError, Title};
use serde::Deserialize;
use serde_json::{json, Value};

/// Naming a place, and limiting it, is for who may place hosts there.
const RESOURCE: &str = "agent";
const MAX_TITLE: usize = 80;
const MOST_TAGS: usize = 12;
const MOST_APPLICATIONS: u32 = 10_000;

/// The application that is there once this action is done, and was not before.
pub(super) fn created(action: &str) -> Option<String> {
    match action.parse::<Action>() {
        Ok(Action::Declare(change)) if change.is_creation() => Some(change.name().into()),
        Ok(Action::Adopt { name, .. }) => Some(name),
        _ => None,
    }
}

/// What a change that succeeded says of the applications of its host.
pub(super) fn learn(store: &mut Store, job: &Job, output: &str) -> Result<(), StoreError> {
    match job.action.parse::<Action>() {
        Ok(Action::Declared) => store.learn_applications(&job.target, &declared(output)),
        _ => forget(store, job),
    }
}

/// The same when somebody looked at the host instead of it answering.
pub(super) fn settle(
    store: &mut Store,
    job: &Job,
    observed: Observation,
) -> Result<(), StoreError> {
    match observed {
        Observation::Applied => forget(store, job),
        Observation::NotApplied => Ok(()),
    }
}

fn forget(store: &mut Store, job: &Job) -> Result<(), StoreError> {
    match job.action.parse::<Action>() {
        Ok(Action::Declare(Change::Remove(name))) => store.forget_application(&job.target, &name),
        _ => Ok(()),
    }
}

fn declared(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(
            |line| match line.split(' ').collect::<Vec<_>>().as_slice() {
                [name, kind, ..] if APPLICATIONS.contains(kind) => Some(*name),
                _ => None,
            },
        )
        .filter(|name| format!("remove {name}").parse::<Action>().is_ok())
        .map(String::from)
        .collect()
}

/// Every creation a quota stops is told in the journal.
pub(super) fn refusal(actor: &str, agent: &str, application: &str, place: &str) -> Decision {
    Decision {
        actor: actor.into(),
        verb: "create".into(),
        target: agent.into(),
        resource: application.into(),
        reference: format!("over the quota of {place}"),
        allowed: false,
        at: 0,
    }
}

/// A quota may have been lowered while the job was waiting.
pub(super) fn excess(store: &Store, job: &Job) -> Result<Option<Decision>, StoreError> {
    let Some(name) = created(&job.action) else {
        return Ok(None);
    };
    let over = store.over_quota(&job.target, &name, job.id)?;
    Ok(over.map(|place| refusal(&job.author, &job.target, &name, &place)))
}

/// Which places and services. Every field narrows it.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct ProjectPage {
    /// Part of a name, an identifier or a tag.
    search: Option<String>,
    tag: Option<String>,
    kind: Option<Kind>,
    organisation: Option<String>,
    project: Option<String>,
    environment: Option<String>,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Project,
    Environment,
    Service,
}

struct Entry {
    kind: Kind,
    organisation: String,
    project: String,
    environment: Option<String>,
    service: Option<(String, String)>,
    title: Title,
    quota: Option<u32>,
    used: Option<usize>,
}

impl Entry {
    fn identifier(&self) -> &str {
        match (&self.service, &self.environment) {
            (Some((_, name)), _) => name,
            (None, Some(environment)) => environment,
            (None, None) => &self.project,
        }
    }

    fn told(&self) -> Value {
        let (agent, service) = self.service.as_ref().map(|(a, s)| (a, s)).unzip();
        json!({
            "kind": match self.kind {
                Kind::Project => "project",
                Kind::Environment => "environment",
                Kind::Service => "service",
            },
            "organisation": self.organisation,
            "project": self.project,
            "environment": self.environment,
            "agent": agent,
            "service": service,
            "name": self.title.name,
            "tags": self.title.tags,
            "quota": self.quota,
            "used": self.used,
        })
    }
}

impl ProjectPage {
    fn holds(&self, one: &Entry) -> bool {
        let is = |asked: &Option<String>, value: &str| asked.as_ref().is_none_or(|a| a == value);
        let words = self.search.as_deref().unwrap_or_default().trim();
        let words = words.to_lowercase();
        let has = |text: &str| text.to_lowercase().contains(&words);
        self.kind.is_none_or(|kind| kind == one.kind)
            && is(&self.organisation, &one.organisation)
            && is(&self.project, &one.project)
            && is(
                &self.environment,
                one.environment.as_deref().unwrap_or_default(),
            )
            && self
                .tag
                .as_ref()
                .is_none_or(|tag| one.title.tags.contains(tag))
            && (has(one.identifier())
                || one.title.name.as_deref().is_some_and(has)
                || one.title.tags.iter().any(|tag| has(tag)))
    }
}

/// A project, one of its environments, or a service of a host. An empty
/// name gives the identifier back, and tags left out do not change.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rename {
    #[serde(default)]
    organisation: Option<String>,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    environment: Option<String>,
    #[serde(default)]
    agent: Option<String>,
    #[serde(default)]
    service: Option<String>,
    name: String,
    #[serde(default)]
    tags: Option<Vec<String>>,
}

impl Rename {
    fn is_right(&self) -> bool {
        (self.name.is_empty() || is_plain(&self.name, MAX_TITLE))
            && self
                .tags
                .as_ref()
                .is_none_or(|tags| tags.len() <= MOST_TAGS && tags.iter().all(|tag| is_slug(tag)))
    }

    fn applied(&self, former: Title) -> Title {
        let name = Some(self.name.trim().to_string()).filter(|name| !name.is_empty());
        let mut tags = self.tags.clone().unwrap_or(former.tags);
        tags.sort_unstable();
        tags.dedup();
        Title { name, tags }
    }

    fn reference(&self, what: &str) -> String {
        let mut text = match self.name.trim() {
            "" => format!("{what}, called by its identifier"),
            name => format!("{what}, called {name}"),
        };
        if let Some(tags) = &self.tags {
            text += &format!(", tags: {}", tags.join(" "));
        }
        text
    }
}

/// `null` lifts the limit: it has to be written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Quota {
    organisation: String,
    project: String,
    #[serde(default)]
    environment: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    applications: Option<u32>,
}

/// A project, or one of its environments.
struct Spot<'a> {
    organisation: &'a str,
    project: &'a str,
    environment: Option<&'a str>,
}

impl Spot<'_> {
    fn is_right(&self) -> bool {
        !self.organisation.is_empty()
            && !self.project.is_empty()
            && self.environment.is_none_or(|one| !one.is_empty())
    }

    fn holds(&self, place: &Place) -> bool {
        place.organisation == self.organisation
            && place.project == self.project
            && self.environment.is_none_or(|one| place.environment == one)
    }

    fn told(&self) -> String {
        let end = self.environment.map_or(String::new(), |e| format!("/{e}"));
        format!("{}/{}{end}", self.organisation, self.project)
    }

    /// Over all of it, and over each host it has: a denial on one is enough.
    fn is_governed(&self, rules: &[Rule], caller: Caller<'_>, hosts: &[(String, Place)]) -> bool {
        let holds = |place: &Place, agent: &str| {
            let object = object(place, agent, RESOURCE);
            decide(rules, caller.principal, Verb::Grant, &object, caller.now)
        };
        let whole = Place {
            organisation: self.organisation.into(),
            project: self.project.into(),
            environment: self.environment.unwrap_or_default().into(),
        };
        holds(&whole, "") && hosts.iter().all(|(agent, place)| holds(place, agent))
    }
}

/// The hosts that are enrolled or have called: one revoked makes no project.
fn hosts(store: &Store) -> Result<Vec<(String, Place)>, StoreError> {
    let mut known = Vec::new();
    for (agent, place) in store.places()? {
        if store.known(&agent)? {
            known.push((agent, place));
        }
    }
    Ok(known)
}

impl Controller {
    /// Decide, record, and tell which hosts are there.
    fn govern(
        &self,
        caller: Caller<'_>,
        spot: &Spot<'_>,
        verb: &str,
        reference: String,
    ) -> Result<Vec<String>, Failure> {
        let mut state = self.state();
        let rules = held(&state.store)?;
        let mut there = hosts(&state.store)?;
        there.retain(|(_, place)| spot.holds(place));
        let allowed = spot.is_governed(&rules, caller, &there);
        state.store.record_decision(&Decision {
            actor: caller.principal.into(),
            verb: verb.into(),
            target: String::new(),
            resource: RESOURCE.into(),
            reference,
            allowed,
            at: 0,
        })?;
        if !allowed {
            return Err(Failure::Refused);
        }
        if there.is_empty() {
            return Err(Failure::Missing);
        }
        Ok(there.into_iter().map(|(agent, _)| agent).collect())
    }

    pub(super) fn api_rename(&self, caller: Caller<'_>, call: Rename) -> Result<Value, Failure> {
        if !call.is_right() {
            return Err(Failure::Bad);
        }
        match (
            &call.organisation,
            &call.project,
            &call.agent,
            &call.service,
        ) {
            (Some(organisation), Some(project), None, None) => {
                let spot = Spot {
                    organisation,
                    project,
                    environment: call.environment.as_deref(),
                };
                if !spot.is_right() {
                    return Err(Failure::Bad);
                }
                self.govern(caller, &spot, "rename", call.reference(&spot.told()))?;
                let mut state = self.state();
                let former = state
                    .store
                    .title_of_place(organisation, project, spot.environment)?;
                let next = call.applied(former);
                state
                    .store
                    .call_place(organisation, project, spot.environment, &next)?;
            }
            (None, None, Some(agent), Some(service)) if call.environment.is_none() => {
                let reference = call.reference("rename");
                self.authorise(caller, Verb::Grant, agent, service, &reference)?;
                let mut state = self.state();
                let named = (agent.clone(), service.clone());
                if !state.store.applications()?.contains(&named) {
                    return Err(Failure::Missing);
                }
                let next = call.applied(state.store.title_of_service(agent, service)?);
                state.store.call_service(agent, service, &next)?;
            }
            _ => return Err(Failure::Bad),
        }
        Ok(json!({}))
    }

    /// What is there stays, even above the limit. Each host is asked what it
    /// has: the count is only as good as its last answer.
    pub(super) fn api_quota(&self, caller: Caller<'_>, call: Quota) -> Result<Value, Failure> {
        let spot = Spot {
            organisation: &call.organisation,
            project: &call.project,
            environment: call.environment.as_deref(),
        };
        if !spot.is_right() || call.applications.is_some_and(|n| n > MOST_APPLICATIONS) {
            return Err(Failure::Bad);
        }
        let most = call
            .applications
            .map_or("no limit".into(), |n| format!("{n} applications"));
        let reference = format!("{}: {most}", spot.told());
        let there = self.govern(caller, &spot, "quota", reference)?;
        self.state().store.set_quota(
            spot.organisation,
            spot.project,
            spot.environment,
            call.applications,
        )?;
        if call.applications.is_some() {
            for agent in there {
                let key = format!("{} counted on {agent} at {}", spot.told(), now());
                self.submit_action(&agent, &key, "declared")?;
            }
        }
        Ok(json!({}))
    }

    /// A place shows when one may read a host or a service of it, and its count
    /// when one may read all its hosts.
    pub(super) fn api_projects(
        &self,
        caller: Caller<'_>,
        page: ProjectPage,
    ) -> Result<Value, Failure> {
        let state = self.state();
        let store = &state.store;
        let rules = held(store)?;
        let sees = |agent: &str, place: &Place, resource: &str| {
            let object = object(place, agent, resource);
            decide(&rules, caller.principal, Verb::Read, &object, caller.now)
        };
        let there = hosts(store)?;
        let applications = store.applications()?;
        let on = |agent: &str| {
            let agent = agent.to_string();
            applications.iter().filter(move |(host, _)| *host == agent)
        };
        let mut entries = Vec::new();
        let mut spots: Vec<(&str, &str, Option<&str>)> = Vec::new();
        for (agent, place) in &there {
            let shown: Vec<_> = on(agent)
                .filter(|(_, name)| sees(agent, place, name))
                .collect();
            if shown.is_empty() && !sees(agent, place, "host") {
                continue;
            }
            spots.push((&place.organisation, &place.project, None));
            let environment = Some(place.environment.as_str());
            spots.push((&place.organisation, &place.project, environment));
            for (_, name) in shown {
                entries.push(Entry {
                    kind: Kind::Service,
                    organisation: place.organisation.clone(),
                    project: place.project.clone(),
                    environment: Some(place.environment.clone()),
                    title: store.title_of_service(agent, name)?,
                    service: Some((agent.clone(), name.clone())),
                    quota: None,
                    used: None,
                });
            }
        }
        spots.sort_unstable();
        spots.dedup();
        for (organisation, project, environment) in spots {
            let spot = Spot {
                organisation,
                project,
                environment,
            };
            let within: Vec<_> = there.iter().filter(|(_, p)| spot.holds(p)).collect();
            let is_whole = within.iter().all(|(agent, p)| sees(agent, p, "host"));
            let used = within.iter().map(|(agent, _)| on(agent).count()).sum();
            entries.push(Entry {
                kind: match environment {
                    Some(_) => Kind::Environment,
                    None => Kind::Project,
                },
                organisation: organisation.into(),
                project: project.into(),
                environment: environment.map(String::from),
                service: None,
                title: store.title_of_place(organisation, project, environment)?,
                quota: store.quota(organisation, project, environment)?,
                used: is_whole.then_some(used),
            });
        }
        entries.sort_by(|a, b| {
            let key = |one: &Entry| {
                (
                    one.organisation.clone(),
                    one.project.clone(),
                    one.environment.clone(),
                    one.service.clone(),
                )
            };
            key(a).cmp(&key(b))
        });
        Ok(entries
            .iter()
            .filter(|one| page.holds(one))
            .map(Entry::told)
            .collect())
    }

    /// Queue nothing that a quota has no room for, and say so in the journal.
    pub(super) fn submit_counted(
        store: &mut Store,
        agent: &str,
        key: &str,
        action: &str,
        author: &str,
    ) -> Result<Job, ControllerError> {
        let name = created(action);
        match store.submit_creating(agent, key, action, author, name.as_deref()) {
            Err(StoreError::OverQuota(place)) => {
                let name = name.unwrap_or_default();
                store.record_decision(&refusal(author, agent, &name, &place))?;
                Err(StoreError::OverQuota(place).into())
            }
            done => Ok(done?.job),
        }
    }

    /// Give up a job that no longer has room, when it is its turn.
    pub(super) fn give_up(
        store: &mut Store,
        job: &Job,
        refused: &Decision,
    ) -> Result<(), ControllerError> {
        store.record_decision(refused)?;
        store.set_output(job.id, &refused.reference)?;
        store.advance(job.id, JobState::Failed)?;
        Ok(())
    }
}
