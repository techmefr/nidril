mod api;
mod boards;
mod flaws;
mod places;

use crate::{inventory, wire};
use aws_lc_rs::digest::{digest, SHA256};
use nidril_core::{
    access::{decide, Effect, Object, Rule, Verb},
    approval::{approve, Plan},
    job::{JobState, Observation},
    teams::{expand, may_give, may_join, may_leave, Member},
};
use nidril_exec::{shown, Action, Script, Step};
use nidril_pki::{Authority, Role, Validity};
use nidril_store::{Decision, Job, Store, StoreError};

pub use nidril_store::{Place, Seen};
use rustls::{pki_types::CertificateDer, ServerConfig, ServerConnection, StreamOwned};
use std::{
    collections::BTreeMap,
    fmt, io,
    net::{IpAddr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_CONNECTIONS: usize = 32;
/// Long polls leave room for result reports.
const MAX_POLLS: usize = 24;
const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// For the handshake and the whole request, however slowly it arrives.
const REQUEST_DEADLINE: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(50);
/// A running job outlives its agent's silence by no more than this; the
/// executor gives up well before.
const LEASE: Duration = Duration::from_secs(120);
/// A job nobody picked up is not run late.
const PATIENCE: Duration = Duration::from_secs(24 * 3600);
/// Before the second attempt at a read; four times as long before the third.
const BACKOFF: Duration = Duration::from_secs(10);
const RETRIES: u32 = 2;
/// The longest a job may run before nobody can say how it is doing.
const DEADLINE: Duration = Duration::from_secs(3600);
const EXPIRED: &str = "expired before an agent took it";

#[derive(Debug)]
pub enum ControllerError {
    Store(StoreError),
    /// The job does not belong to the agent reporting on it.
    NotYours,
    UnknownAction,
    /// The job was never handed out, or is already settled differently.
    NotExpected,
    /// No rule lets this principal do this here.
    Refused,
}

impl fmt::Display for ControllerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(e) => e.fmt(f),
            Self::NotYours => f.write_str("job belongs to another agent"),
            Self::UnknownAction => f.write_str("unknown action"),
            Self::NotExpected => f.write_str("no report is expected for this job"),
            Self::Refused => f.write_str("not allowed"),
        }
    }
}
impl std::error::Error for ControllerError {}

impl From<StoreError> for ControllerError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

/// An operator and the current time. The rules are the controller's own: a
/// caller never brings them.
#[derive(Clone, Copy, Debug)]
pub struct Caller<'a> {
    pub principal: &'a str,
    pub now: u64,
}

/// The rules as each operator has them, by themselves or by their teams.
fn held(store: &Store) -> Result<Vec<Rule>, ControllerError> {
    Ok(expand(&store.rules()?, &store.members()?))
}

/// The verb a queued action needs, and the resource it touches.
fn need(action: &str) -> Result<(Verb, String), ControllerError> {
    if action == "diagnose" {
        return Ok((Verb::Read, "host".into()));
    }
    match action.parse::<Action>() {
        Ok(
            Action::Status(application)
            | Action::Builds(application)
            | Action::Visits(application)
            | Action::Foresee {
                name: application, ..
            }
            | Action::Draw {
                name: application, ..
            },
        ) => Ok((Verb::Read, application)),
        // A right of its own: reading a status is not reading journals.
        Ok(Action::Logs(_) | Action::Find { .. } | Action::Build { .. }) => {
            Ok((Verb::Read, "logs".into()))
        }
        // Neither is knowing where an application is weak.
        Ok(
            Action::Vulnerabilities(_)
            | Action::Uses(_)
            | Action::Explanation(_)
            | Action::Decisions,
        ) => Ok((Verb::Read, "vulnerabilities".into())),
        // Living with a flaw is not for whoever deploys the application.
        Ok(Action::Decide(_)) => Ok((Verb::Deploy, "vulnerabilities".into())),
        // Changing a running service takes the same right as deploying it.
        Ok(Action::Service { name, .. }) => Ok((Verb::Deploy, name)),
        // What is written since the copy is set aside, then erased.
        Ok(Action::Restore { name, .. }) => Ok((Verb::Deploy, name)),
        // A right of its own: deploying an application never gives this one.
        Ok(Action::Point(_)) => Ok((Verb::Deploy, "dns".into())),
        // Neither does it give the whole host.
        Ok(Action::Upgrade(_) | Action::Generation(_)) => Ok((Verb::Deploy, "system".into())),
        Ok(Action::Events) => Ok((Verb::Read, "host".into())),
        // Who may choose where it goes may have it sent there again.
        Ok(Action::Resend(_)) => Ok((Verb::Deploy, "host".into())),
        // It may hold the data of anyone: a right on one application is not enough.
        Ok(Action::Adopt { .. }) => Ok((Verb::Deploy, "host".into())),
        // Whoever may make this application may read what it asks for.
        Ok(Action::Propose { name, .. }) => Ok((Verb::Deploy, name)),
        // Who may change how a relay is reached may try it.
        Ok(Action::Files(group) | Action::Mail { group, .. }) => Ok((Verb::Deploy, group)),
        // Whoever deploys an application knows when it is expected to be down.
        Ok(Action::Silence(asked)) => Ok((Verb::Deploy, asked.name().into())),
        Ok(Action::Scripts) => Ok((Verb::Read, "host".into())),
        // Each script has its own right: who may clean a disk may not do the rest.
        Ok(Action::Script(
            Script::Run { name, .. }
            | Script::Stop(name)
            | Script::Suspend(name)
            | Script::Resume(name),
        )) => Ok((Verb::Deploy, format!("nidril-script-{name}"))),
        // Whoever deploys an application already runs what reads its database.
        Ok(Action::Database(database)) => Ok((Verb::Deploy, database.name().into())),
        Ok(Action::Inspect(_) | Action::Ports | Action::Capabilities) => {
            Ok((Verb::Read, "host".into()))
        }
        Ok(Action::Rollback { application, .. }) => Ok((Verb::Rollback, application)),
        // Creating or removing an application is deploying it.
        Ok(Action::Declare(change)) => Ok((Verb::Deploy, change.name().into())),
        // What an application is given changes what it does.
        Ok(Action::Variable(variable)) => Ok((Verb::Deploy, variable.application().into())),
        // Names tell what an application talks to: a right of their own.
        Ok(Action::Variables) => Ok((Verb::Read, "variables".into())),
        Ok(
            Action::Declared
            | Action::Clone { .. }
            | Action::Probes
            | Action::Signin
            | Action::Metrics
            | Action::Requests
            | Action::Speed
            | Action::Certificates
            | Action::Audit
            | Action::Disks
            | Action::Space
            | Action::Silences
            | Action::Signals
            | Action::Devices
            | Action::Uplink
            | Action::Mesh
            | Action::Nas(_)
            | Action::Domains
            | Action::Found
            | Action::Units
            | Action::Accounts
            | Action::Support
            | Action::System
            | Action::Generations
            | Action::Firewall
            | Action::Backups
            | Action::Dns
            | Action::Databases
            | Action::Blocked
            | Action::Updates
            | Action::Previews
            | Action::Stages
            | Action::Pages
            | Action::Copies,
        ) => Ok((Verb::Read, "host".into())),
        // Giving a release up is going back; showing it to more people is not.
        Ok(Action::Step(step @ Step::Abandon { .. })) => {
            Ok((Verb::Rollback, step.application().into()))
        }
        Ok(Action::Step(step)) => Ok((Verb::Deploy, step.application().into())),
        // The same right as choosing the tool that blocks.
        Ok(Action::Unblock(_)) => Ok((Verb::Deploy, "guard".into())),
        Err(_) => Err(ControllerError::UnknownAction),
    }
}

/// What is given to the resource of this action takes a right of its own.
fn lender(action: &str) -> Option<String> {
    match action.parse::<Action>() {
        Ok(Action::Declare(change)) => change.lender().map(String::from),
        _ => None,
    }
}

struct Renewal {
    authority: Authority,
    lifetime: Duration,
    window: Duration,
}

struct State {
    store: Store,
    /// Who was last refused for calling from elsewhere, from where and when.
    elsewhere: Option<(String, IpAddr, u64)>,
    /// Who watches which build, and when it was last written in the audit.
    watched: BTreeMap<(String, String), u64>,
}

/// A journal is asked for every few seconds while it is watched: once a minute is
/// written in the audit, and an answer is only kept until the next ones came.
const WATCHED: u64 = 60;
const SLICES: &str = "build * * *";
const SLICE_KEPT: u64 = 15;

/// The build a reading follows, for one that goes on from a line.
fn followed(action: &str) -> Option<String> {
    match action.parse() {
        Ok(Action::Build {
            name,
            id,
            from: Some(_),
        }) => Some(format!("{name} {id}")),
        _ => None,
    }
}

const STALE: &str = "the plan changed, or was never approved";

/// Who asked, where it would run and what it would do.
fn digest_of(job: &Job, place: &Place) -> String {
    let plan = serde_json::json!([
        job.author,
        job.target,
        place.organisation,
        place.project,
        place.environment,
        job.action,
    ]);
    digest(&SHA256, plan.to_string().as_bytes())
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// An approval holds for the plan it was given for. A change queued before its
/// environment was protected has none. Cutting the line to a host that was
/// revoked takes none: nobody has to agree for an access to end.
fn stale(store: &Store, job: &Job) -> Result<bool, ControllerError> {
    let place = store.place_of(&job.target)?;
    if let Some(approved) = store.approved(job.id)? {
        return Ok(place.map(|place| digest_of(job, &place)) != Some(approved));
    }
    if let Some(host) = job.action.strip_prefix("part ") {
        if !store.enrolled_agents()?.iter().any(|one| one == host) {
            return Ok(false);
        }
    }
    let (verb, _) = need(&job.action)?;
    Ok(match place {
        Some(place) if verb != Verb::Read => {
            store.is_protected(&place.organisation, &place.environment)?
        }
        _ => false,
    })
}

pub struct Controller {
    state: Mutex<State>,
    open: AtomicUsize,
    polling: AtomicUsize,
    renewal: Option<Renewal>,
    backoff: Duration,
    patience: Duration,
    deadline: Duration,
}

/// A clock before 1970 reads as the far future: every dated right has expired.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(i64::MAX as u64, |d| d.as_secs())
}

fn fingerprint(certificate: &CertificateDer<'_>) -> Vec<u8> {
    digest(&SHA256, certificate.as_ref()).as_ref().to_vec()
}

impl Controller {
    /// Running jobs are left as they are: their agents may still answer.
    pub fn new(store: Store) -> Self {
        Self {
            state: Mutex::new(State {
                store,
                elsewhere: None,
                watched: BTreeMap::new(),
            }),
            open: AtomicUsize::new(0),
            polling: AtomicUsize::new(0),
            renewal: None,
            backoff: BACKOFF,
            patience: PATIENCE,
            deadline: DEADLINE,
        }
    }

    /// The delay before a failed read is tried again.
    pub fn backoff(mut self, delay: Duration) -> Self {
        self.backoff = delay;
        self
    }

    /// How long a job may wait for its agent before it is given up.
    pub fn patience(mut self, delay: Duration) -> Self {
        self.patience = delay;
        self
    }

    /// How long a job may run.
    pub fn deadline(mut self, limit: Duration) -> Self {
        self.deadline = limit;
        self
    }

    /// Time passes even when nobody calls: settle it before reading or handing
    /// out work. A silent agent leaves its job in doubt, and a stale one fails.
    fn expire(&self) -> Result<(), ControllerError> {
        let mut state = self.state();
        for job in state.store.all_running()? {
            let seen = state.store.seen_at(&job.target)?;
            if seen.is_some_and(|at| now().saturating_sub(at) > LEASE.as_secs()) {
                settled(state.store.advance(job.id, JobState::Unknown))?;
            }
        }
        // It may have changed something: in doubt, never failed or tried again.
        for job in state.store.running_for(self.deadline.as_secs())? {
            if settled(state.store.advance(job.id, JobState::Unknown))? {
                state.store.set_output(job.id, "ran past its time limit")?;
            }
        }
        for job in state.store.queued_for(self.patience.as_secs())? {
            if settled(state.store.advance(job.id, JobState::Failed))? {
                state.store.set_output(job.id, EXPIRED)?;
            }
        }
        Ok(())
    }

    /// Let agents replace a certificate that has less than `window` left by one
    /// valid for `lifetime`.
    pub fn renewing(mut self, authority: Authority, lifetime: Duration, window: Duration) -> Self {
        self.renewal = Some(Renewal {
            authority,
            lifetime,
            window,
        });
        self
    }

    fn due(&self, peer: &[u8]) -> bool {
        let Some(renewal) = &self.renewal else {
            return false;
        };
        let expiry = self.state().store.expiry_of(peer).ok().flatten();
        expiry.is_some_and(|at| at.saturating_sub(now()) < renewal.window.as_secs())
    }

    /// Sign the agent's new key, under the name it is already enrolled with.
    fn renew(&self, peer: &[u8], agent: &str, request: &str) -> Option<CertificateDer<'static>> {
        if !self.due(peer) {
            return None;
        }
        let renewal = self.renewal.as_ref()?;
        let request = wire::from_hex(request)?;
        let at = now();
        let validity = Validity {
            // Allow for a host whose clock is slightly behind.
            from: time::OffsetDateTime::from_unix_timestamp(i64::try_from(at).ok()?).ok()?
                - time::Duration::minutes(5),
            lifetime: time::Duration::try_from(renewal.lifetime).ok()? + time::Duration::minutes(5),
        };
        let certificate = renewal
            .authority
            .issue(&request, agent, Role::Agent, validity)
            .ok()?;
        let expires = at.saturating_add(renewal.lifetime.as_secs());
        let mut state = self.state();
        state
            .store
            .record_decision(&Decision {
                actor: agent.into(),
                verb: "renew".into(),
                target: agent.into(),
                resource: "agent".into(),
                reference: format!("certificate until {expires}"),
                allowed: true,
                at: 0,
            })
            .ok()?;
        let next = fingerprint(&certificate);
        let done = state.store.renew(peer, &next, agent, expires).ok()?;
        done.then_some(certificate)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A certificate from the authority is not enough: it must be registered.
    pub fn enrol(
        &self,
        certificate: &CertificateDer<'_>,
        agent: &str,
    ) -> Result<(), ControllerError> {
        self.state().store.enrol(&fingerprint(certificate), agent)?;
        Ok(())
    }

    pub fn enrol_until(
        &self,
        certificate: &CertificateDer<'_>,
        agent: &str,
        expires_at: u64,
    ) -> Result<(), ControllerError> {
        self.state()
            .store
            .enrol_until(&fingerprint(certificate), agent, expires_at)?;
        Ok(())
    }

    /// The other hosts are told to cut their line to it. That waits for
    /// nobody's agreement: it only takes an access away.
    pub fn revoke(&self, agent: &str) -> Result<(), ControllerError> {
        let mut state = self.state();
        let enrolled = state.store.enrolled_agents()?;
        state.store.revoke(agent)?;
        let cut = format!("part {agent}");
        if !enrolled.iter().any(|one| one == agent) || cut.parse::<Action>().is_err() {
            return Ok(());
        }
        let at = now();
        for other in enrolled.iter().filter(|one| *one != agent) {
            let key = format!("{cut} on {other} at {at}");
            let job = state.store.submit_by(other, &key, &cut, "local")?.job;
            if job.state == JobState::Requested {
                state.store.advance(job.id, JobState::Planned)?;
                state.store.advance(job.id, JobState::Queued)?;
            }
        }
        Ok(())
    }

    pub(crate) fn never_seen(&self) -> Result<Vec<String>, ControllerError> {
        Ok(self.state().store.never_seen()?)
    }

    /// Every agent that has called, with when and what it reported.
    pub fn agents(&self) -> Result<Vec<Seen>, ControllerError> {
        Ok(self.state().store.heartbeats()?)
    }

    /// Queue a diagnostic for an agent. The same key returns the same job.
    pub fn submit(&self, agent: &str, key: &str) -> Result<i64, ControllerError> {
        self.submit_action(agent, key, "diagnose")
    }

    /// Queue one of the listed actions; anything else is refused here already.
    /// A submission interrupted part way is completed by submitting it again.
    pub fn submit_action(
        &self,
        agent: &str,
        key: &str,
        action: &str,
    ) -> Result<i64, ControllerError> {
        self.submit_from(agent, key, action, "local")
    }

    fn submit_from(
        &self,
        agent: &str,
        key: &str,
        action: &str,
        author: &str,
    ) -> Result<i64, ControllerError> {
        let (verb, _) = need(action)?;
        let mut state = self.state();
        let mut job = Self::submit_counted(&mut state.store, agent, key, action, author)?;
        if job.state == JobState::Requested {
            job = state.store.advance(job.id, JobState::Planned)?;
        }
        if job.state == JobState::Planned {
            let guarded = verb != Verb::Read
                && match state.store.place_of(agent)? {
                    Some(place) => state
                        .store
                        .is_protected(&place.organisation, &place.environment)?,
                    None => false,
                };
            let next = if guarded {
                JobState::AwaitingApproval
            } else {
                JobState::Queued
            };
            job = state.store.advance(job.id, next)?;
        }
        Ok(job.id)
    }

    pub fn place(&self, agent: &str, place: Place) -> Result<(), ControllerError> {
        self.state().store.place(agent, &place)?;
        Ok(())
    }

    /// For local setup by whoever administers the controller: not checked.
    pub fn add_rule(&self, rule: &Rule) -> Result<(), ControllerError> {
        self.state().store.add_rule(rule)?;
        Ok(())
    }

    /// An operator hands out a right: never more than they hold.
    pub fn grant_as(&self, caller: Caller<'_>, rule: &Rule) -> Result<(), ControllerError> {
        let mut state = self.state();
        let (rules, members) = (state.store.rules()?, state.store.members()?);
        let allowed = may_give(&rules, &members, caller.principal, rule, caller.now);
        state.store.record_decision(&Decision {
            actor: caller.principal.into(),
            verb: "grant".into(),
            target: rule.scope.host.clone().unwrap_or_default(),
            resource: rule.scope.resource.clone().unwrap_or_default(),
            reference: format!("{:?} {:?} to {}", rule.effect, rule.verb, rule.principal),
            allowed,
            at: 0,
        })?;
        if !allowed {
            return Err(ControllerError::Refused);
        }
        state.store.add_rule(rule)?;
        Ok(())
    }

    /// Register a certificate until a date. Needs the right to grant on the host.
    pub fn enrol_as(
        &self,
        caller: Caller<'_>,
        certificate: &CertificateDer<'_>,
        agent: &str,
        expires_at: u64,
    ) -> Result<(), ControllerError> {
        self.authorise(
            caller,
            Verb::Grant,
            agent,
            "agent",
            &format!("until {expires_at}"),
        )?;
        self.state()
            .store
            .enrol_until(&fingerprint(certificate), agent, expires_at)?;
        Ok(())
    }

    pub fn revoke_as(&self, caller: Caller<'_>, agent: &str) -> Result<(), ControllerError> {
        self.authorise(caller, Verb::Grant, agent, "agent", "revoke")?;
        self.revoke(agent)
    }

    /// Taking a rule away needs the same standing as writing its opposite:
    /// lifting a denial is handing out a right, so never more than one holds.
    pub fn remove_rule_as(&self, caller: Caller<'_>, rule: &Rule) -> Result<(), ControllerError> {
        let mut state = self.state();
        let mut others = state.store.rules()?;
        others.retain(|r| r != rule);
        let effect = match rule.effect {
            Effect::Allow => Effect::Deny,
            Effect::Deny => Effect::Allow,
        };
        let opposite = Rule {
            effect,
            ..rule.clone()
        };
        let members = state.store.members()?;
        let allowed = may_give(&others, &members, caller.principal, &opposite, caller.now);
        state.store.record_decision(&Decision {
            actor: caller.principal.into(),
            verb: "ungrant".into(),
            target: rule.scope.host.clone().unwrap_or_default(),
            resource: rule.scope.resource.clone().unwrap_or_default(),
            reference: format!("{:?} {:?} to {}", rule.effect, rule.verb, rule.principal),
            allowed,
            at: 0,
        })?;
        if !allowed {
            return Err(ControllerError::Refused);
        }
        state.store.remove_rule(rule)?;
        Ok(())
    }

    /// Put someone in a team, or take them out of it.
    pub fn change_member_as(
        &self,
        caller: Caller<'_>,
        member: &Member,
        joins: bool,
    ) -> Result<(), ControllerError> {
        let mut state = self.state();
        let (rules, members) = (state.store.rules()?, state.store.members()?);
        let may = if joins { may_join } else { may_leave };
        let allowed = may(&rules, &members, caller.principal, member, caller.now);
        state.store.record_decision(&Decision {
            actor: caller.principal.into(),
            verb: if joins { "join" } else { "leave" }.into(),
            target: String::new(),
            resource: format!("@{}", member.team),
            reference: format!("{} of {}", member.principal, member.organisation),
            allowed,
            at: 0,
        })?;
        if !allowed {
            return Err(ControllerError::Refused);
        }
        if joins {
            state.store.add_member(member)?;
        } else {
            state.store.remove_member(member)?;
        }
        Ok(())
    }

    /// Decide and record, before anything is changed. An agent with no known
    /// place is refused.
    fn authorise(
        &self,
        caller: Caller<'_>,
        verb: Verb,
        agent: &str,
        resource: &str,
        reference: &str,
    ) -> Result<(), ControllerError> {
        self.decide_on(caller, verb, agent, resource, reference, None)
    }

    /// The same. Decided each time, but not written again when the same person was
    /// let watch the same build less than a minute ago; a refusal always is.
    fn decide_on(
        &self,
        caller: Caller<'_>,
        verb: Verb,
        agent: &str,
        resource: &str,
        reference: &str,
        build: Option<&str>,
    ) -> Result<(), ControllerError> {
        let mut state = self.state();
        let rules = held(&state.store)?;
        let allowed = state.store.place_of(agent)?.is_some_and(|place| {
            let object = Object {
                organisation: place.organisation,
                project: place.project,
                environment: place.environment,
                host: agent.into(),
                resource: resource.into(),
            };
            decide(&rules, caller.principal, verb, &object, caller.now)
        });
        if let Some(build) = build.filter(|_| allowed) {
            let recent = |at: &u64| caller.now.saturating_sub(*at) < WATCHED;
            state.watched.retain(|_, at| recent(at));
            let key = (caller.principal.into(), format!("{agent} {build}"));
            if state.watched.contains_key(&key) {
                return Ok(());
            }
            state.watched.insert(key, caller.now);
        }
        state.store.record_decision(&Decision {
            actor: caller.principal.into(),
            verb: format!("{verb:?}").to_lowercase(),
            target: agent.into(),
            resource: resource.into(),
            reference: reference.into(),
            allowed,
            at: 0,
        })?;
        allowed.then_some(()).ok_or(ControllerError::Refused)
    }

    /// The entry points for an operator: each one is checked and recorded.
    pub fn submit_as(
        &self,
        caller: Caller<'_>,
        agent: &str,
        key: &str,
        action: &str,
    ) -> Result<i64, ControllerError> {
        let (verb, resource) = need(action)?;
        let build = followed(action);
        self.decide_on(caller, verb, agent, &resource, key, build.as_deref())?;
        if build.is_some() {
            self.state().store.forget(agent, SLICES, SLICE_KEPT)?;
        }
        if let Some(lender) = lender(action) {
            self.authorise(caller, verb, agent, &lender, key)?;
        }
        self.submit_from(agent, key, action, caller.principal)
    }

    /// From this computer, like the other choices that loosen or tighten what
    /// operators can do.
    pub fn protect(
        &self,
        organisation: &str,
        environment: &str,
        protected: bool,
    ) -> Result<(), ControllerError> {
        self.state()
            .store
            .protect(organisation, environment, protected)?;
        Ok(())
    }

    /// What an approver is asked to agree to, as one digest. `None` for a job
    /// on a host that has no place.
    pub fn plan_digest(&self, id: i64) -> Result<Option<String>, ControllerError> {
        let state = self.state();
        let job = state.store.job(id)?;
        let place = state.store.place_of(&job.target)?;
        Ok(place.map(|place| digest_of(&job, &place)))
    }

    /// Let a waiting job run. It takes the right to approve there, it is never
    /// the job's own author who does, and the approval is of the plan shown.
    pub fn approve_as(
        &self,
        caller: Caller<'_>,
        id: i64,
        plan_shown: &str,
    ) -> Result<JobState, ControllerError> {
        let mut state = self.state();
        let job = state.store.job(id)?;
        let (_, resource) = need(&job.action)?;
        let rules = held(&state.store)?;
        let place = state.store.place_of(&job.target)?;
        let current = place.as_ref().map(|place| digest_of(&job, place));
        let approved = place.is_some_and(|place| {
            let plan = Plan {
                author: job.author.clone(),
                target: Object {
                    organisation: place.organisation,
                    project: place.project,
                    environment: place.environment,
                    host: job.target.clone(),
                    resource: resource.clone(),
                },
                changes: vec![shown(&job.action)],
            };
            approve(&rules, caller.principal, &plan, false, caller.now).is_ok()
        });
        state.store.record_decision(&Decision {
            actor: caller.principal.into(),
            verb: "approve".into(),
            target: job.target.clone(),
            resource,
            reference: id.to_string(),
            allowed: approved,
            at: 0,
        })?;
        if !approved {
            return Err(ControllerError::Refused);
        }
        if job.state != JobState::AwaitingApproval || current.as_deref() != Some(plan_shown) {
            return Err(ControllerError::NotExpected);
        }
        Ok(state.store.approve(id, plan_shown)?.state)
    }

    /// Cancelling needs the same right as asking for the job.
    pub fn cancel_as(&self, caller: Caller<'_>, id: i64) -> Result<JobState, ControllerError> {
        let job = self.state().store.job(id)?;
        let (verb, resource) = need(&job.action)?;
        self.authorise(caller, verb, &job.target, &resource, &id.to_string())?;
        self.cancel(id)
    }

    /// Settling a doubtful job states what happened on the host: it needs the
    /// right to approve there.
    pub fn reconcile_as(
        &self,
        caller: Caller<'_>,
        id: i64,
        observed: Observation,
    ) -> Result<(), ControllerError> {
        let job = self.state().store.job(id)?;
        let (_, resource) = need(&job.action)?;
        self.authorise(
            caller,
            Verb::Approve,
            &job.target,
            &resource,
            &id.to_string(),
        )?;
        self.reconcile(id, observed)
    }

    pub fn decisions(&self) -> Result<Vec<Decision>, ControllerError> {
        Ok(self.state().store.decisions()?)
    }

    pub fn job_state(&self, id: i64) -> Result<JobState, ControllerError> {
        self.expire()?;
        Ok(self.state().store.job(id)?.state)
    }

    pub fn output(&self, id: i64) -> Option<String> {
        self.state().store.output(id).ok().flatten()
    }

    /// Settle a job in doubt after an operator looked at the target.
    pub fn reconcile(&self, id: i64, observed: Observation) -> Result<(), ControllerError> {
        let mut state = self.state();
        let job = state.store.reconcile(id, observed)?;
        places::settle(&mut state.store, &job, observed)?;
        Ok(())
    }

    /// Cancel a job that has not started; a running one is only flagged.
    pub fn cancel(&self, id: i64) -> Result<JobState, ControllerError> {
        Ok(self.state().store.request_cancel(id)?.state)
    }

    /// An unreadable store lets nobody in.
    fn agent_of(&self, peer: &[u8]) -> Option<String> {
        self.state().store.enrolled_at(peer, now()).ok().flatten()
    }

    /// An agent asks for work only once it has dealt with the previous job:
    /// one still running is therefore in doubt.
    fn doubt_unreported(&self, agent: &str) -> Result<(), ControllerError> {
        let mut state = self.state();
        if let Some(job) = state.store.running(agent)? {
            state.store.advance(job.id, JobState::Unknown)?;
        }
        Ok(())
    }

    /// Whether the controller itself gave this failed job up: every attempt
    /// used, or nobody took it in time.
    pub fn abandoned(&self, job: &Job) -> Result<bool, ControllerError> {
        Ok(job.state == JobState::Failed
            && (job.attempts >= RETRIES
                || self.state().store.output(job.id)?.as_deref() == Some(EXPIRED)))
    }

    /// Registration is checked under the same lock as the handout, so a
    /// revocation also stops a poll already open.
    fn take(&self, peer: &[u8]) -> Result<Option<Job>, ControllerError> {
        self.expire()?;
        let mut state = self.state();
        let Some(agent) = state.store.enrolled_at(peer, now())? else {
            return Ok(None);
        };
        let job = loop {
            let Some(job) = state.store.next_queued(&agent)? else {
                return Ok(None);
            };
            if !stale(&state.store, &job)? {
                let Some(refused) = places::excess(&state.store, &job)? else {
                    break job;
                };
                Self::give_up(&mut state.store, &job, &refused)?;
                continue;
            }
            state.store.set_output(job.id, STALE)?;
            state.store.advance(job.id, JobState::Failed)?;
        };
        match state.store.advance(job.id, JobState::Running) {
            Ok(job) => Ok(Some(job)),
            Err(StoreError::TargetBusy(_)) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn report(&self, agent: &str, id: i64, body: &str) -> Result<(), ControllerError> {
        let mut state = self.state();
        let job = state.store.job(id)?;
        if job.target != agent {
            return Err(ControllerError::NotYours);
        }
        let (verdict, output) = body.split_once('\n').unwrap_or((body, ""));
        let (next, observed) = if verdict == "ok" {
            (JobState::Succeeded, Observation::Applied)
        } else {
            (JobState::Failed, Observation::NotApplied)
        };
        match job.state {
            JobState::Running => {
                // Reading again is harmless; a change is never repeated unasked.
                let again = next == JobState::Failed
                    && job.attempts < RETRIES
                    && matches!(need(&job.action), Ok((Verb::Read, _)))
                    && !state.store.cancel_requested(id)?;
                if again {
                    let delay = self.backoff.as_secs() << (2 * job.attempts);
                    state.store.requeue(id, delay)?;
                } else {
                    state.store.advance(id, next)?;
                }
            }
            JobState::Unknown => {
                state.store.reconcile(id, observed)?;
            }
            // The same report again: its acknowledgement was lost.
            done if done == next && state.store.output(id)?.as_deref() == Some(output) => {
                return Ok(());
            }
            _ => return Err(ControllerError::NotExpected),
        }
        state.store.set_output(id, output)?;
        if next == JobState::Succeeded {
            // The job is done either way: the next reading tells the same again.
            if let Err(e) = flaws::learn(&mut state.store, &job, output, now()) {
                eprintln!("the follow-up of the flaws was not written: {e}");
            }
            if let Err(e) = places::learn(&mut state.store, &job, output) {
                eprintln!("the applications of {agent} were not counted: {e}");
            }
        }
        Ok(())
    }

    /// Serve connections. `wait` bounds a long poll.
    pub fn serve(
        self: Arc<Self>,
        listener: TcpListener,
        tls: Arc<ServerConfig>,
        wait: Duration,
    ) -> io::Result<()> {
        for socket in listener.incoming() {
            let socket = match socket {
                Ok(socket) => socket,
                Err(e) => {
                    eprintln!("accept failed: {e}");
                    thread::sleep(STEP);
                    continue;
                }
            };
            if self.open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                self.open.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let controller = self.clone();
            let tls = tls.clone();
            thread::spawn(move || {
                if let Err(e) = controller.answer(socket, tls, wait) {
                    eprintln!("connection refused or lost: {e}");
                }
                controller.open.fetch_sub(1, Ordering::SeqCst);
            });
        }
        Ok(())
    }

    fn answer(&self, socket: TcpStream, tls: Arc<ServerConfig>, wait: Duration) -> io::Result<()> {
        socket.set_write_timeout(Some(IO_TIMEOUT))?;
        let from = socket.peer_addr()?.ip();
        let connection = ServerConnection::new(tls).map_err(io::Error::other)?;
        let timed = Timed {
            socket,
            until: Instant::now() + REQUEST_DEADLINE,
        };
        let mut stream = StreamOwned::new(connection, timed);
        let request = wire::read(&mut stream)?;
        let peer = stream
            .conn
            .peer_certificates()
            .and_then(|chain| chain.first())
            .map(fingerprint)
            .unwrap_or_default();
        let path = request
            .start
            .strip_prefix("POST ")
            .and_then(|rest| rest.strip_suffix(" HTTP/1.1"))
            .unwrap_or("");
        if let Some(call) = path.strip_prefix("/api/") {
            let Some(principal) = self.operator_of(&peer, from) else {
                return finish(&mut stream, "403 Forbidden", "");
            };
            let (status, body) = self.api(&principal, call, &request.body);
            return finish(&mut stream, status, &body);
        }
        let Some(agent) = self.agent_of(&peer) else {
            return finish(&mut stream, "403 Forbidden", "");
        };
        self.state().store.settle(&peer).map_err(io::Error::other)?;
        if path == "/poll" {
            let report = inventory::clean(&request.body);
            self.state()
                .store
                .heartbeat(&agent, now(), &report)
                .map_err(io::Error::other)?;
            self.doubt_unreported(&agent).map_err(io::Error::other)?;
            return self.poll(&mut stream, &peer, wait);
        }
        if path == "/renew" {
            return match self.renew(&peer, &agent, &request.body) {
                Some(certificate) => {
                    finish(&mut stream, "200 OK", &wire::to_hex(certificate.as_ref()))
                }
                None => finish(&mut stream, "409 Conflict", ""),
            };
        }
        let Some(id) = path
            .strip_prefix("/result/")
            .and_then(|id| id.parse::<i64>().ok())
        else {
            return finish(&mut stream, "404 Not Found", "");
        };
        match self.report(&agent, id, &request.body) {
            Ok(()) => finish(&mut stream, "204 No Content", ""),
            Err(_) => finish(&mut stream, "409 Conflict", ""),
        }
    }

    fn poll(&self, stream: &mut Tls, peer: &[u8], wait: Duration) -> io::Result<()> {
        let held = self.polling.fetch_add(1, Ordering::SeqCst) < MAX_POLLS;
        let wait = if held { wait } else { Duration::ZERO };
        let outcome = self.hand_out(stream, peer, wait);
        self.polling.fetch_sub(1, Ordering::SeqCst);
        outcome
    }

    fn hand_out(&self, stream: &mut Tls, peer: &[u8], wait: Duration) -> io::Result<()> {
        let started = Instant::now();
        loop {
            // An agent that left, by restarting say, must not be handed work.
            if abandoned(&stream.sock.socket) {
                return Ok(());
            }
            if let Some(job) = self.take(peer).map_err(io::Error::other)? {
                let sent = finish(stream, "200 OK", &format!("{} {}", job.id, job.action));
                if sent.is_err() {
                    // Delivery is in doubt: never hand the job out twice.
                    let _ = self.state().store.advance(job.id, JobState::Unknown);
                }
                return sent;
            }
            // Work first: a renewal that keeps failing must not stop the jobs.
            if self.due(peer) {
                return finish(stream, "205 Reset Content", "");
            }
            if started.elapsed() >= wait {
                return finish(stream, "204 No Content", "");
            }
            thread::sleep(STEP);
        }
    }
}

/// A polling agent sends nothing more: anything to read, even the end of the
/// stream, means it has gone.
fn abandoned(socket: &TcpStream) -> bool {
    if socket.set_nonblocking(true).is_err() {
        return true;
    }
    let seen = socket.peek(&mut [0]);
    if socket.set_nonblocking(false).is_err() {
        return true;
    }
    !matches!(seen, Err(e) if e.kind() == io::ErrorKind::WouldBlock)
}

/// A socket whose reads share one deadline: a timeout per read would let a
/// client hold its slot for ever by sending a byte now and then.
struct Timed {
    socket: TcpStream,
    until: Instant,
}

impl io::Read for Timed {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.socket.set_read_timeout(Some(left))?;
        io::Read::read(&mut self.socket, buffer)
    }
}

impl io::Write for Timed {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        io::Write::write(&mut self.socket, buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        io::Write::flush(&mut self.socket)
    }
}

type Tls = StreamOwned<ServerConnection, Timed>;

fn finish(stream: &mut Tls, status: &str, body: &str) -> io::Result<()> {
    wire::write(stream, &format!("HTTP/1.1 {status}"), body)?;
    stream.conn.send_close_notify();
    io::Write::flush(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_a_variable_is_deploying_and_its_names_are_a_right_of_their_own() {
        let set = format!("set shop TOKEN {}", "a".repeat(120));
        let deploy = (Verb::Deploy, "shop".to_string());
        assert_eq!(need(&set).unwrap(), deploy);
        assert_eq!(need("unset shop TOKEN").unwrap(), deploy);
        assert_eq!(
            need("variables").unwrap(),
            (Verb::Read, "variables".to_string())
        );
        // Seeing that it was published is not reading its journal.
        assert_eq!(
            need("builds shop").unwrap(),
            (Verb::Read, "shop".to_string())
        );
        assert_eq!(
            need("build shop 3").unwrap(),
            (Verb::Read, "logs".to_string())
        );
        assert_eq!(
            need("share company shop").unwrap(),
            (Verb::Deploy, "shop".to_string())
        );
        let sealed = "b".repeat(64);
        let promotion = format!("promote shop draft {} {sealed}", "a".repeat(40));
        assert_eq!(need(&promotion).unwrap(), deploy);
        assert!(need("promote shop draft").is_err());
        assert_eq!(need("restore shop 1a2b3c4d").unwrap(), deploy);
        assert!(need("restore shop latest").is_err());
        assert_eq!(need("recall shop").unwrap(), deploy);
        assert_eq!(need("load shop old.sql").unwrap(), deploy);
        assert_eq!(
            need("point www.example.org 0123456789abcdef").unwrap(),
            (Verb::Deploy, "dns".to_string())
        );
        assert_eq!(need("dns").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(
            need("uses log4j").unwrap(),
            (Verb::Read, "vulnerabilities".to_string())
        );
        assert_eq!(need("system").unwrap(), (Verb::Read, "host".to_string()));
        let whole = (Verb::Deploy, "system".to_string());
        assert_eq!(need("upgrade prepare").unwrap(), whole);
        assert_eq!(need("upgrade restart").unwrap(), whole);
        assert!(need("upgrade apply latest").is_err());
        assert_eq!(
            need("generations").unwrap(),
            (Verb::Read, "host".to_string())
        );
        assert_eq!(need("generation keep 42 before-move").unwrap(), whole);
        assert_eq!(need("generation release 42").unwrap(), whole);
        assert!(need("generation keep 42 ../etc").is_err());
        assert_eq!(need("events").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(
            need("resend 0123456789ab").unwrap(),
            (Verb::Deploy, "host".to_string())
        );
        assert_eq!(need("scripts").unwrap(), (Verb::Read, "host".to_string()));
        let clean = (Verb::Deploy, "nidril-script-clean-store".to_string());
        assert_eq!(need("script run clean-store days=30").unwrap(), clean);
        assert_eq!(need("script stop clean-store").unwrap(), clean);
        assert!(need("script run clean-store days=$(id)").is_err());
        assert_eq!(need("accounts").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(need("support").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(need("disks").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(
            need("files photos").unwrap(),
            (Verb::Deploy, "photos".to_string())
        );
        assert_eq!(
            need("mail relay me@example.org").unwrap(),
            (Verb::Deploy, "relay".to_string())
        );
        assert_eq!(
            need("silence shop 4h moving it").unwrap(),
            (Verb::Deploy, "shop".to_string())
        );
        assert_eq!(
            need("unsilence host").unwrap(),
            (Verb::Deploy, "host".to_string())
        );
        assert_eq!(need("silences").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(
            need("draw shop rate orders 5m 24h").unwrap(),
            (Verb::Read, "shop".to_string())
        );
        assert_eq!(
            need("draw host cpu 24h").unwrap(),
            (Verb::Read, "host".to_string())
        );
        assert_eq!(
            need("foresee shop rate orders 5m above 1").unwrap(),
            (Verb::Read, "shop".to_string())
        );
        assert_eq!(
            need("rule shop busy rate orders 5m above 1").unwrap(),
            (Verb::Deploy, "shop".to_string())
        );
        assert_eq!(need("domains").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(need("found").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(
            need("adopt docker old_wiki wiki").unwrap(),
            (Verb::Deploy, "host".to_string())
        );
        assert_eq!(need("uplink").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(need("mesh").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(
            need("serve shop far").unwrap(),
            (Verb::Deploy, "shop".to_string())
        );
        assert_eq!(need("nas attic").unwrap(), (Verb::Read, "host".to_string()));
        let asked = "https://forge.example/me/shop main";
        assert_eq!(
            need(&format!("propose shop {asked}")).unwrap(),
            (Verb::Deploy, "shop".to_string())
        );
        assert_eq!(
            need("clone shop trial").unwrap(),
            (Verb::Read, "host".to_string())
        );
        let all = format!("together shop + create node shop {asked} + create database shop-db mariadb + attach shop shop-db");
        assert_eq!(need(&all).unwrap(), (Verb::Deploy, "shop".to_string()));
        assert_eq!(lender(&all).as_deref(), Some("shop-db"));
        assert_eq!(need("devices").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(need("signals").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(need("units").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(need("space").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(need("databases").unwrap(), (Verb::Read, "host".to_string()));
        assert_eq!(lender("share company shop").as_deref(), Some("company"));
        assert_eq!(lender("announce open shop").as_deref(), Some("open"));
        assert_eq!(lender("attach shop ledger").as_deref(), Some("ledger"));
        assert_eq!(lender("detach shop"), None);
        assert_eq!(lender("join shop"), None);
        assert!(need("set shop TOKEN plain").is_err());
    }

    #[test]
    fn a_malformed_renewal_request_enrols_nothing() {
        let path = std::env::temp_dir().join(format!("nidril-renew-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let at = time::OffsetDateTime::now_utc();
        let authority = Authority::generate(Validity {
            from: at,
            lifetime: time::Duration::days(2),
        })
        .unwrap();
        let day = Duration::from_secs(86_400);
        let controller = Controller::new(Store::open(&path).unwrap()).renewing(authority, day, day);
        let certificate = CertificateDer::from(vec![4, 5, 6]);
        let peer = fingerprint(&certificate);
        controller
            .enrol_until(&certificate, "lab", now() + 60)
            .unwrap();
        for request in ["", "zz", "abc", "00ff"] {
            assert!(controller.renew(&peer, "lab", request).is_none());
        }
        assert!(controller.decisions().unwrap().is_empty());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_revoked_certificate_is_handed_nothing_even_mid_poll() {
        let path = std::env::temp_dir().join(format!("nidril-revoke-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let controller = Controller::new(Store::open(&path).unwrap());
        let certificate = CertificateDer::from(vec![1, 2, 3]);
        let peer = fingerprint(&certificate);
        controller.enrol(&certificate, "lab").unwrap();
        let id = controller.submit("lab", "a").unwrap();
        controller.revoke("lab").unwrap();
        assert!(controller.take(&peer).unwrap().is_none());
        assert_eq!(controller.job_state(id).unwrap(), JobState::Queued);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn the_others_cut_their_line_to_a_revoked_host_without_waiting_for_an_agreement() {
        let path = std::env::temp_dir().join(format!("nidril-cut-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let controller = Controller::new(Store::open(&path).unwrap());
        let certificates = [1, 2, 3].map(|n| CertificateDer::from(vec![n]));
        for (certificate, name) in certificates.iter().zip(["lost", "near", "far"]) {
            controller.enrol(certificate, name).unwrap();
        }
        let place = Place {
            organisation: "home".into(),
            project: "site".into(),
            environment: "production".into(),
        };
        controller.place("near", place).unwrap();
        let early = controller
            .submit_action("near", "early", "part far")
            .unwrap();
        controller.protect("home", "production", true).unwrap();
        controller.revoke("nobody").unwrap();
        assert!(controller
            .take(&fingerprint(&certificates[1]))
            .unwrap()
            .is_none());
        controller.revoke("lost").unwrap();
        for certificate in &certificates[1..] {
            let job = controller.take(&fingerprint(certificate)).unwrap().unwrap();
            assert_eq!(job.action, "part lost");
        }
        assert_eq!(controller.job_state(early).unwrap(), JobState::Failed);
        assert!(controller
            .take(&fingerprint(&certificates[0]))
            .unwrap()
            .is_none());
        std::fs::remove_file(&path).unwrap();
    }
}

#[cfg(test)]
mod authorization {
    use super::*;
    use nidril_core::access::Scope;

    fn rule(verb: Verb, resource: &str) -> Rule {
        Rule {
            principal: "ana".into(),
            effect: Effect::Allow,
            verb,
            scope: Scope {
                organisation: "home".into(),
                resource: Some(resource.into()),
                ..Scope::default()
            },
            not_before: None,
            expires_at: None,
        }
    }

    #[test]
    fn an_operator_does_only_what_a_rule_allows_and_every_decision_is_kept() {
        let path = std::env::temp_dir().join(format!("nidril-authz-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let controller = Controller::new(Store::open(&path).unwrap());
        controller.add_rule(&rule(Verb::Read, "blog")).unwrap();
        let ana = Caller {
            principal: "ana",
            now: 1,
        };
        let status = |key| controller.submit_as(ana, "lab", key, "status blog");
        assert!(matches!(status("unplaced"), Err(ControllerError::Refused)));

        let place = Place {
            organisation: "home".into(),
            project: "site".into(),
            environment: "production".into(),
        };
        controller.place("lab", place).unwrap();
        let id = status("a").unwrap();
        let other = controller.submit_as(ana, "lab", "b", "status shop");
        assert!(matches!(other, Err(ControllerError::Refused)));
        let mallory = Caller {
            principal: "mallory",
            ..ana
        };
        let cancel = controller.cancel_as(mallory, id);
        assert!(matches!(cancel, Err(ControllerError::Refused)));
        assert_eq!(controller.job_state(id).unwrap(), JobState::Queued);
        assert!(matches!(
            controller.reconcile_as(ana, id, Observation::Applied),
            Err(ControllerError::Refused)
        ));
        assert_eq!(controller.cancel_as(ana, id).unwrap(), JobState::Cancelled);
        let wider = Rule {
            principal: "bob".into(),
            ..rule(Verb::Read, "blog")
        };
        assert!(matches!(
            controller.grant_as(ana, &wider),
            Err(ControllerError::Refused)
        ));

        let kept: Vec<_> = controller
            .decisions()
            .unwrap()
            .into_iter()
            .map(|d| (d.actor, d.verb, d.allowed))
            .collect();
        let line = |actor: &str, verb: &str, allowed| (actor.into(), verb.into(), allowed);
        assert_eq!(
            kept,
            [
                line("ana", "read", false),
                line("ana", "read", true),
                line("ana", "read", false),
                line("mallory", "read", false),
                line("ana", "approve", false),
                line("ana", "read", true),
                line("ana", "grant", false),
            ]
        );
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_watched_build_is_decided_each_time_and_written_once_a_minute() {
        let path = std::env::temp_dir().join(format!("nidril-watched-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let controller = Controller::new(Store::open(&path).unwrap());
        controller.add_rule(&rule(Verb::Read, "logs")).unwrap();
        let place = Place {
            organisation: "home".into(),
            project: "site".into(),
            environment: "production".into(),
        };
        controller.place("lab", place).unwrap();
        let ask = |principal: &str, now: u64, action: &str| {
            let caller = Caller { principal, now };
            controller.submit_as(
                caller,
                "lab",
                &format!("{principal} {now} {action}"),
                action,
            )
        };
        let written = || controller.decisions().unwrap().len();
        for now in 100..130 {
            ask("ana", now, &format!("build shop 4 {now}")).unwrap();
        }
        assert_eq!(written(), 1);
        ask("ana", 130, "build shop 5 0").unwrap();
        ask("ana", 160, "build shop 4 200").unwrap();
        assert_eq!(written(), 3);
        // Read whole, it is written each time, like any other reading.
        ask("ana", 161, "build shop 4").unwrap();
        ask("ana", 162, "build shop 4").unwrap();
        assert_eq!(written(), 5);
        for now in 170..173 {
            let refused = ask("bob", now, "build shop 4 0");
            assert!(matches!(refused, Err(ControllerError::Refused)));
        }
        assert_eq!(written(), 8);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn enrolling_and_lifting_a_denial_are_bounded_by_the_grant_one_holds() {
        let path = std::env::temp_dir().join(format!("nidril-grant-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let controller = Controller::new(Store::open(&path).unwrap());
        let place = Place {
            organisation: "home".into(),
            project: "site".into(),
            environment: "production".into(),
        };
        controller.place("lab", place).unwrap();
        let denial = Rule {
            principal: "bob".into(),
            effect: Effect::Deny,
            ..rule(Verb::Rollback, "agent")
        };
        controller.add_rule(&denial).unwrap();
        controller.add_rule(&rule(Verb::Grant, "agent")).unwrap();
        let ana = Caller {
            principal: "ana",
            now: 1,
        };
        let certificate = CertificateDer::from(vec![9]);
        assert!(matches!(
            controller.remove_rule_as(ana, &denial),
            Err(ControllerError::Refused)
        ));
        controller.add_rule(&rule(Verb::Rollback, "agent")).unwrap();
        controller.remove_rule_as(ana, &denial).unwrap();
        controller
            .enrol_as(ana, &certificate, "lab", u32::MAX.into())
            .unwrap();
        controller.revoke_as(ana, "lab").unwrap();
        assert!(controller.decisions().unwrap().iter().all(|d| d.at > 0));
        std::fs::remove_file(&path).unwrap();
    }
}

/// Another process may have moved the job between the reading and the writing:
/// that is not a failure of this call.
fn settled(moved: Result<nidril_store::Job, StoreError>) -> Result<bool, StoreError> {
    match moved {
        Ok(_) => Ok(true),
        Err(StoreError::Illegal(_)) => Ok(false),
        Err(e) => Err(e),
    }
}
