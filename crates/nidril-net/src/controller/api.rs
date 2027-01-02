//! The operator API: every call is made by a named operator, checked against
//! the rules, and every change is recorded. Operators are registered and
//! removed on the controller's host only, so the API cannot mint an identity
//! that speaks for someone else.

use super::{
    boards::Board,
    fingerprint, flaws,
    flaws::{FlawChange, FlawPage},
    held, need, now, Caller, Controller, ControllerError,
};
use crate::{networks::hold, wire};
use nidril_core::{
    access::{decide, Effect, Object, Rule, Scope, Verb},
    job::{JobState, Observation},
    teams::{expand, governs, is_team, may_give, team_of, Member},
};
use nidril_exec::shown;
use nidril_pki::{Role, Validity};
use nidril_store::{Decision, Job, Place, StoreError};
use rustls::pki_types::CertificateDer;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::IpAddr;

/// Longer than a long poll and its retry.
const ONLINE_SECONDS: u64 = 90;
/// Raised only by a change that breaks an existing client.
const API_VERSION: u32 = 1;
/// What each call takes and answers, as OpenAPI.
const SCHEMA: &str = include_str!("../../openapi.json");
const JOBS_READ: usize = 500;
const JOBS_SHOWN: usize = 100;
const AUDIT_SHOWN: usize = 200;
const CERTIFICATE_DAYS: u64 = 90;
const MOST_BOARDS: usize = 20;
/// How long the same refusal is not written again.
const QUIET: u64 = 60;

pub(super) enum Failure {
    Bad,
    Missing,
    Refused,
    Conflict,
    /// A quota leaves no room: which one.
    Full(String),
    Unavailable,
}

impl Failure {
    fn reply(&self) -> (&'static str, Value) {
        let (status, error) = match self {
            Self::Bad => ("400 Bad Request", "unreadable request"),
            Self::Missing => ("404 Not Found", "not found"),
            Self::Refused => ("403 Forbidden", "not allowed"),
            Self::Conflict => ("409 Conflict", "not possible in this state"),
            Self::Full(reason) => ("409 Conflict", reason.as_str()),
            Self::Unavailable => ("500 Internal Server Error", "the controller failed"),
        };
        (status, json!({ "error": error }))
    }
}

impl From<StoreError> for Failure {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::UnknownJob(_) => Self::Missing,
            StoreError::Illegal(_) | StoreError::KeyReused(_) | StoreError::TargetBusy(_) => {
                Self::Conflict
            }
            StoreError::EmptyField => Self::Bad,
            e @ StoreError::OverQuota(_) => Self::Full(e.to_string()),
            e => {
                eprintln!("api: {e}");
                Self::Unavailable
            }
        }
    }
}

impl From<ControllerError> for Failure {
    fn from(e: ControllerError) -> Self {
        match e {
            ControllerError::Store(e) => e.into(),
            ControllerError::Refused => Self::Refused,
            ControllerError::UnknownAction => Self::Bad,
            ControllerError::NotYours | ControllerError::NotExpected => Self::Conflict,
        }
    }
}

/// Which part of the job list. Every field narrows it.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct JobPage {
    /// The last id of the previous page.
    before: Option<i64>,
    limit: Option<usize>,
    state: Option<String>,
    agent: Option<String>,
    /// Only the failed jobs the controller gave up on.
    abandoned: bool,
}

/// Which part of the audit, newest first.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct AuditPage {
    skip: usize,
    limit: Option<usize>,
    actor: Option<String>,
    allowed: Option<bool>,
}

fn page_size(asked: Option<usize>, most: usize) -> Result<usize, Failure> {
    match asked {
        Some(0) => Err(Failure::Bad),
        Some(n) => Ok(n.min(most)),
        None => Ok(most),
    }
}

const STATES: [JobState; 9] = [
    JobState::Requested,
    JobState::Planned,
    JobState::AwaitingApproval,
    JobState::Queued,
    JobState::Running,
    JobState::Succeeded,
    JobState::Failed,
    JobState::Cancelled,
    JobState::Unknown,
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Submit {
    agent: String,
    key: String,
    action: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberBody {
    organisation: String,
    team: String,
    principal: String,
}

impl MemberBody {
    fn member(self) -> Result<Member, Failure> {
        let is_known = !self.organisation.is_empty()
            && is_team(&self.team)
            && !self.principal.is_empty()
            && team_of(&self.principal).is_none();
        is_known
            .then_some(Member {
                organisation: self.organisation,
                team: self.team,
                principal: self.principal,
            })
            .ok_or(Failure::Bad)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ById {
    id: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approve {
    id: i64,
    digest: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reconcile {
    id: i64,
    applied: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Placement {
    agent: String,
    organisation: String,
    project: String,
    environment: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Enrol {
    agent: String,
    /// The signing request, in hexadecimal.
    request: String,
    days: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ByAgent {
    agent: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ByName {
    name: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RuleBody {
    principal: String,
    effect: String,
    verb: String,
    organisation: String,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    environment: Option<String>,
    #[serde(default)]
    host: Option<String>,
    #[serde(default)]
    resource: Option<String>,
    #[serde(default)]
    not_before: Option<u64>,
    #[serde(default)]
    expires_at: Option<u64>,
}

const VERBS: [(Verb, &str); 7] = [
    (Verb::Read, "read"),
    (Verb::ReadSecret, "read-secret"),
    (Verb::Plan, "plan"),
    (Verb::Deploy, "deploy"),
    (Verb::Rollback, "rollback"),
    (Verb::Approve, "approve"),
    (Verb::Grant, "grant"),
];

impl RuleBody {
    fn rule(self) -> Result<Rule, Failure> {
        let effect = match self.effect.as_str() {
            "allow" => Effect::Allow,
            "deny" => Effect::Deny,
            _ => return Err(Failure::Bad),
        };
        let verb = VERBS
            .iter()
            .find_map(|(verb, word)| (*word == self.verb).then_some(*verb))
            .ok_or(Failure::Bad)?;
        if self.principal.is_empty() || self.organisation.is_empty() {
            return Err(Failure::Bad);
        }
        if team_of(&self.principal).is_some_and(|team| !is_team(team)) {
            return Err(Failure::Bad);
        }
        Ok(Rule {
            principal: self.principal,
            effect,
            verb,
            scope: Scope {
                organisation: self.organisation,
                project: self.project,
                environment: self.environment,
                host: self.host,
                resource: self.resource,
            },
            not_before: self.not_before,
            expires_at: self.expires_at,
        })
    }

    fn from(rule: Rule) -> Self {
        Self {
            principal: rule.principal,
            effect: match rule.effect {
                Effect::Allow => "allow".into(),
                Effect::Deny => "deny".into(),
            },
            verb: VERBS
                .iter()
                .find_map(|(verb, word)| (*verb == rule.verb).then(|| word.to_string()))
                .unwrap_or_default(),
            organisation: rule.scope.organisation,
            project: rule.scope.project,
            environment: rule.scope.environment,
            host: rule.scope.host,
            resource: rule.scope.resource,
            not_before: rule.not_before,
            expires_at: rule.expires_at,
        }
    }
}

fn word(state: JobState) -> &'static str {
    match state {
        JobState::Requested => "requested",
        JobState::Planned => "planned",
        JobState::AwaitingApproval => "awaiting_approval",
        JobState::Queued => "queued",
        JobState::Running => "running",
        JobState::Succeeded => "succeeded",
        JobState::Failed => "failed",
        JobState::Cancelled => "cancelled",
        JobState::Unknown => "unknown",
    }
}

fn summary(job: &Job) -> Value {
    json!({
        "id": job.id,
        "agent": job.target,
        "action": shown(&job.action),
        "key": job.key,
        "state": word(job.state),
        "attempts": job.attempts,
        "author": job.author,
    })
}

fn parse<'a, T: Deserialize<'a>>(body: &'a str) -> Result<T, Failure> {
    serde_json::from_str(body).map_err(|_| Failure::Bad)
}

pub(super) fn object(place: &Place, agent: &str, resource: &str) -> Object {
    Object {
        organisation: place.organisation.clone(),
        project: place.project.clone(),
        environment: place.environment.clone(),
        host: agent.into(),
        resource: resource.into(),
    }
}

impl Controller {
    /// Register an operator's certificate until a date. Local setup only.
    pub fn add_operator(
        &self,
        certificate: &CertificateDer<'_>,
        principal: &str,
        expires_at: u64,
        networks: Option<&str>,
    ) -> Result<(), ControllerError> {
        self.state().store.enrol_operator(
            &fingerprint(certificate),
            principal,
            expires_at,
            networks,
        )?;
        Ok(())
    }

    pub fn remove_operator(&self, principal: &str) -> Result<(), ControllerError> {
        self.state().store.revoke_operator(principal)?;
        Ok(())
    }

    /// The operator this certificate stands for, when it may call from there.
    /// An unreadable store lets nobody in.
    pub(super) fn operator_of(&self, peer: &[u8], from: IpAddr) -> Option<String> {
        let found = self.state().store.operator_at(peer, now()).ok().flatten();
        let (principal, networks) = found?;
        if networks.is_none_or(|networks| hold(&networks, from)) {
            return Some(principal);
        }
        self.note_elsewhere(principal, from);
        None
    }

    /// Kept in the journal, once a minute for the same call: a loop must not
    /// fill it.
    fn note_elsewhere(&self, principal: String, from: IpAddr) {
        let at = now();
        let mut state = self.state();
        let is_told = state.elsewhere.as_ref().is_some_and(|(who, place, since)| {
            *who == principal && *place == from && at < since.saturating_add(QUIET)
        });
        if is_told {
            return;
        }
        let refused = Decision {
            actor: principal.clone(),
            verb: "connect".into(),
            target: "controller".into(),
            resource: String::new(),
            reference: format!("from {from}, outside its networks"),
            allowed: false,
            at,
        };
        match state.store.record_decision(&refused) {
            Ok(()) => state.elsewhere = Some((principal, from, at)),
            Err(e) => eprintln!("a refusal could not be kept: {e}"),
        }
    }

    /// Answer one operator call. Returns the status line and a JSON body.
    pub(super) fn api(&self, principal: &str, call: &str, body: &str) -> (&'static str, String) {
        let caller = Caller {
            principal,
            now: now(),
        };
        let (status, value) = match self.dispatch(caller, call, body) {
            Ok(value) => ("200 OK", value),
            Err(failure) => failure.reply(),
        };
        (status, value.to_string())
    }

    fn dispatch(&self, caller: Caller<'_>, call: &str, body: &str) -> Result<Value, Failure> {
        self.expire()?;
        match call {
            "schema" => serde_json::from_str(SCHEMA).map_err(|_| Failure::Unavailable),
            "me" => Ok(json!({ "principal": caller.principal })),
            "agents" => self.api_agents(caller),
            "health" => self.api_health(caller),
            "jobs" => self.api_jobs(caller, parse(body)?),
            "job" => self.api_job(caller, parse::<ById>(body)?.id),
            "submit" => {
                let call: Submit = parse(body)?;
                if call.agent.is_empty() || call.key.is_empty() {
                    return Err(Failure::Bad);
                }
                let id = self.submit_as(caller, &call.agent, &call.key, &call.action)?;
                Ok(json!({ "id": id }))
            }
            "cancel" => {
                let state = self
                    .cancel_as(caller, parse::<ById>(body)?.id)
                    .map_err(hidden)?;
                Ok(json!({ "state": word(state) }))
            }
            "approve" => {
                let call: Approve = parse(body)?;
                let state = self
                    .approve_as(caller, call.id, &call.digest)
                    .map_err(hidden)?;
                Ok(json!({ "state": word(state) }))
            }
            "reconcile" => {
                let call: Reconcile = parse(body)?;
                let observed = if call.applied {
                    Observation::Applied
                } else {
                    Observation::NotApplied
                };
                self.reconcile_as(caller, call.id, observed)
                    .map_err(hidden)?;
                Ok(json!({}))
            }
            "place" => self.api_place(caller, parse(body)?),
            "enrol" => self.api_enrol(caller, parse(body)?),
            "revoke" => {
                self.revoke_as(caller, &parse::<ByAgent>(body)?.agent)?;
                Ok(json!({}))
            }
            "rules" => self.api_rules(caller),
            "grant" => {
                let rule = parse::<RuleBody>(body)?.rule()?;
                self.grant_as(caller, &rule)?;
                Ok(json!({}))
            }
            "ungrant" => {
                let rule = parse::<RuleBody>(body)?.rule()?;
                self.remove_rule_as(caller, &rule)?;
                Ok(json!({}))
            }
            "members" => self.api_members(caller),
            "join" | "leave" => {
                let member = parse::<MemberBody>(body)?.member()?;
                self.change_member_as(caller, &member, call == "join")?;
                Ok(json!({}))
            }
            "boards" => {
                let kept = self.state().store.boards(caller.principal)?;
                let boards: Result<Vec<Value>, _> =
                    kept.iter().map(|text| serde_json::from_str(text)).collect();
                boards.map(Value::Array).map_err(|_| Failure::Unavailable)
            }
            "board" => {
                let board: Board = parse(body)?;
                if !board.is_right() {
                    return Err(Failure::Bad);
                }
                let text = serde_json::to_string(&board).map_err(|_| Failure::Unavailable)?;
                let mut state = self.state();
                let is_kept =
                    state
                        .store
                        .keep_board(caller.principal, &board.name, &text, MOST_BOARDS)?;
                is_kept.then(|| json!({})).ok_or(Failure::Conflict)
            }
            "unboard" => {
                let name = parse::<ByName>(body)?.name;
                let is_gone = self.state().store.drop_board(caller.principal, &name)?;
                is_gone.then(|| json!({})).ok_or(Failure::Missing)
            }
            "flaws" => self.api_flaws(caller, parse(body)?),
            "flaw" => self.api_flaw(caller, parse(body)?),
            "projects" => self.api_projects(caller, parse(body)?),
            "rename" => self.api_rename(caller, parse(body)?),
            "quota" => self.api_quota(caller, parse(body)?),
            "audit" => self.api_audit(caller, parse(body)?),
            _ => Err(Failure::Missing),
        }
    }

    /// Whether the rules let the caller see this; reading is not recorded.
    fn sees(&self, rules: &[Rule], caller: Caller<'_>, agent: &str, resource: &str) -> bool {
        let place = self.state().store.place_of(agent).ok().flatten();
        place.is_some_and(|place| {
            decide(
                rules,
                caller.principal,
                Verb::Read,
                &object(&place, agent, resource),
                caller.now,
            )
        })
    }

    fn all_rules(&self) -> Result<Vec<Rule>, Failure> {
        Ok(held(&self.state().store)?)
    }

    fn api_agents(&self, caller: Caller<'_>) -> Result<Value, Failure> {
        let rules = self.all_rules()?;
        let seen = self.agents()?;
        let mut list = Vec::new();
        for seen in seen {
            if !self.sees(&rules, caller, &seen.agent, "host") {
                continue;
            }
            let place = self.state().store.place_of(&seen.agent)?;
            let inventory: serde_json::Map<String, Value> = seen
                .inventory
                .lines()
                .filter_map(|line| line.split_once('='))
                .map(|(name, value)| (name.into(), value.into()))
                .collect();
            list.push(json!({
                "agent": seen.agent,
                "seen_at": seen.seen_at,
                "online": caller.now.saturating_sub(seen.seen_at) <= ONLINE_SECONDS,
                "inventory": inventory,
                "place": place.map(|p| json!({
                    "organisation": p.organisation,
                    "project": p.project,
                    "environment": p.environment,
                })),
            }));
        }
        Ok(Value::Array(list))
    }

    /// The controller answering is its own health; a silent agent degrades the
    /// fleet, not the controller.
    fn api_health(&self, caller: Caller<'_>) -> Result<Value, Failure> {
        let rules = self.all_rules()?;
        let silent = self
            .never_seen()?
            .into_iter()
            .filter(|agent| self.sees(&rules, caller, agent, "host"))
            .count();
        let agents = self.api_agents(caller)?;
        let agents = agents.as_array().map_or(&[][..], Vec::as_slice);
        let online = agents.iter().filter(|a| a["online"] == true).count();
        let offline = agents.len() - online + silent;
        Ok(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "api": API_VERSION,
            "schema": nidril_store::SCHEMA_VERSION,
            "controller": "ok",
            "agents": { "online": online, "offline": offline },
            "status": if offline == 0 { "ok" } else { "degraded" },
        }))
    }

    fn visible(&self, rules: &[Rule], caller: Caller<'_>, job: &Job) -> bool {
        need(&job.action)
            .is_ok_and(|(_, resource)| self.sees(rules, caller, &job.target, &resource))
    }

    fn api_jobs(&self, caller: Caller<'_>, page: JobPage) -> Result<Value, Failure> {
        let size = page_size(page.limit, JOBS_SHOWN)?;
        if let Some(state) = &page.state {
            if !STATES.iter().any(|s| word(*s) == state) {
                return Err(Failure::Bad);
            }
        }
        let wanted = |job: &Job| {
            page.state.as_ref().is_none_or(|s| word(job.state) == s)
                && page.agent.as_ref().is_none_or(|a| &job.target == a)
        };
        let rules = self.all_rules()?;
        let mut before = page.before.unwrap_or(i64::MAX);
        let mut list = Vec::new();
        // Read on until the page is full: what is filtered out must not end it.
        loop {
            let jobs = self.state().store.jobs_before(before, JOBS_READ)?;
            let Some(oldest) = jobs.last().map(|job| job.id) else {
                break;
            };
            for job in jobs.iter().filter(|job| wanted(job)) {
                if list.len() == size {
                    break;
                }
                if page.abandoned && !self.abandoned(job).map_err(Failure::from)? {
                    continue;
                }
                if self.visible(&rules, caller, job) {
                    list.push(summary(job));
                }
            }
            if list.len() == size || jobs.len() < JOBS_READ {
                break;
            }
            before = oldest;
        }
        Ok(Value::Array(list))
    }

    /// A job one may not see answers as one that does not exist.
    fn api_job(&self, caller: Caller<'_>, id: i64) -> Result<Value, Failure> {
        let rules = self.all_rules()?;
        let job = self.state().store.job(id)?;
        if !self.visible(&rules, caller, &job) {
            return Err(Failure::Missing);
        }
        let mut value = summary(&job);
        value["output"] = self.output(id).into();
        value["digest"] = self.plan_digest(id)?.into();
        value["cancel_requested"] = self.state().store.cancel_requested(id)?.into();
        Ok(value)
    }

    /// Moving a host changes which rules reach it: it takes the right to grant
    /// where it goes, and where it was.
    fn api_place(&self, caller: Caller<'_>, call: Placement) -> Result<Value, Failure> {
        let Placement {
            agent,
            organisation,
            project,
            environment,
        } = call;
        if [&agent, &organisation, &project, &environment]
            .iter()
            .any(|part| part.is_empty())
        {
            return Err(Failure::Bad);
        }
        let next = Place {
            organisation,
            project,
            environment,
        };
        let mut state = self.state();
        let rules = held(&state.store)?;
        let holds = |place: &Place| {
            let object = object(place, &agent, "agent");
            decide(&rules, caller.principal, Verb::Grant, &object, caller.now)
        };
        let allowed = holds(&next)
            && match state.store.place_of(&agent)? {
                Some(current) => holds(&current),
                // A host already known but never placed is set up locally.
                None => !state.store.known(&agent)?,
            };
        state.store.record_decision(&Decision {
            actor: caller.principal.into(),
            verb: "place".into(),
            target: agent.clone(),
            resource: "agent".into(),
            reference: format!(
                "{}/{}/{}",
                next.organisation, next.project, next.environment
            ),
            allowed,
            at: 0,
        })?;
        if !allowed {
            return Err(Failure::Refused);
        }
        state.store.place(&agent, &next)?;
        Ok(json!({}))
    }

    /// Sign an agent's request and register it until the certificate ends.
    fn api_enrol(&self, caller: Caller<'_>, call: Enrol) -> Result<Value, Failure> {
        let renewal = self.renewal.as_ref().ok_or(Failure::Unavailable)?;
        if call.agent.is_empty() || !(1..=CERTIFICATE_DAYS).contains(&call.days) {
            return Err(Failure::Bad);
        }
        let request = wire::from_hex(&call.request).ok_or(Failure::Bad)?;
        let expires = caller.now.saturating_add(call.days * 86_400);
        let from = i64::try_from(caller.now)
            .ok()
            .and_then(|at| time::OffsetDateTime::from_unix_timestamp(at).ok())
            .ok_or(Failure::Unavailable)?;
        let validity = Validity {
            from: from - time::Duration::minutes(5),
            lifetime: time::Duration::days(call.days as i64) + time::Duration::minutes(5),
        };
        let certificate = renewal
            .authority
            .issue(&request, &call.agent, Role::Agent, validity)
            .map_err(|_| Failure::Bad)?;
        self.enrol_as(caller, &certificate, &call.agent, expires)?;
        Ok(json!({
            "certificate": wire::to_hex(certificate.as_ref()),
            "authority": wire::to_hex(renewal.authority.certificate().as_ref()),
            "expires_at": expires,
        }))
    }

    /// One's own rules, and those one could have written.
    fn api_rules(&self, caller: Caller<'_>) -> Result<Value, Failure> {
        let (rules, members) = {
            let state = self.state();
            (state.store.rules()?, state.store.members()?)
        };
        let list: Vec<RuleBody> = rules
            .iter()
            .filter(|rule| {
                expand(std::slice::from_ref(*rule), &members)
                    .iter()
                    .any(|one| one.principal == caller.principal)
                    || may_give(&rules, &members, caller.principal, rule, caller.now)
            })
            .cloned()
            .map(RuleBody::from)
            .collect();
        serde_json::to_value(list).map_err(|_| Failure::Unavailable)
    }

    /// The teams one is in, and those of the organisations one governs.
    fn api_members(&self, caller: Caller<'_>) -> Result<Value, Failure> {
        let (rules, members) = {
            let state = self.state();
            (state.store.rules()?, state.store.members()?)
        };
        let is_in = |team: &Member| {
            members.iter().any(|one| {
                one.principal == caller.principal
                    && one.team == team.team
                    && one.organisation == team.organisation
            })
        };
        let list: Vec<Value> = members
            .iter()
            .filter(|one| {
                is_in(one)
                    || governs(
                        &rules,
                        &members,
                        caller.principal,
                        &one.organisation,
                        caller.now,
                    )
            })
            .map(|one| {
                json!({
                    "organisation": one.organisation,
                    "team": one.team,
                    "principal": one.principal,
                })
            })
            .collect();
        Ok(list.into())
    }

    /// Where the correction of each flaw stands, where one may read the reports.
    fn api_flaws(&self, caller: Caller<'_>, page: FlawPage) -> Result<Value, Failure> {
        if !page.is_right() {
            return Err(Failure::Bad);
        }
        let rules = self.all_rules()?;
        let flaws = self.state().store.flaws()?;
        Ok(flaws
            .iter()
            .filter(|one| page.holds(one))
            .filter(|one| self.sees(&rules, caller, &one.agent, flaws::RESOURCE))
            .map(flaws::told)
            .collect())
    }

    /// Not applicable is for the host to keep, with its reason: it is asked as a
    /// job, like any other way to live with a flaw.
    fn api_flaw(&self, caller: Caller<'_>, change: FlawChange) -> Result<Value, Failure> {
        if !change.is_right() {
            return Err(Failure::Bad);
        }
        let FlawChange {
            agent,
            application,
            flaw,
            ..
        } = &change;
        let found = self.state().store.flaw(agent, application, flaw)?;
        let reference = change.reference(found.as_ref());
        let job = match found.as_ref().and_then(|found| change.action(found)) {
            Some(action) => {
                let key = format!("{reference} at {}", caller.now);
                Some(self.submit_as(caller, agent, &key, &action)?)
            }
            None => {
                self.authorise(caller, Verb::Deploy, agent, flaws::RESOURCE, &reference)?;
                None
            }
        };
        let next = change.applied(found.ok_or(Failure::Missing)?, caller);
        if !self.state().store.follow_flaw(&next)? {
            return Err(Failure::Missing);
        }
        Ok(json!({ "state": flaws::state_of(&next), "job": job }))
    }

    /// One's own decisions, and those on what one may read. Newest first.
    fn api_audit(&self, caller: Caller<'_>, page: AuditPage) -> Result<Value, Failure> {
        let size = page_size(page.limit, AUDIT_SHOWN)?;
        let rules = self.all_rules()?;
        let decisions = self.decisions()?;
        let list = decisions
            .into_iter()
            .rev()
            .filter(|d| {
                let resource = if d.resource.is_empty() {
                    "agent"
                } else {
                    &d.resource
                };
                d.actor == caller.principal || self.sees(&rules, caller, &d.target, resource)
            })
            .filter(|d| page.actor.as_ref().is_none_or(|a| &d.actor == a))
            .filter(|d| page.allowed.is_none_or(|a| d.allowed == a))
            .skip(page.skip)
            .take(size)
            .map(|d| {
                json!({
                    "at": d.at,
                    "actor": d.actor,
                    "verb": d.verb,
                    "target": d.target,
                    "resource": d.resource,
                    "reference": d.reference,
                    "allowed": d.allowed,
                })
            })
            .collect();
        Ok(Value::Array(list))
    }
}

/// Acting on a job one may not act on tells nothing more than a missing one.
fn hidden(e: ControllerError) -> Failure {
    match e {
        ControllerError::Refused => Failure::Missing,
        e => e.into(),
    }
}
