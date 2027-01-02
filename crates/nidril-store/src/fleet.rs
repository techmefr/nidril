//! What the controller must still know after a restart: which certificate is
//! which agent, where each agent's host belongs, and the access rules.

use crate::{Store, StoreError};
use nidril_core::access::{Effect, Rule, Scope, Verb};
use nidril_core::teams::{team_of, Member};
use rusqlite::{params, types::Type};

pub(crate) const ADD_FLEET: &str = "
CREATE TABLE enrolments (
    fingerprint BLOB PRIMARY KEY,
    agent TEXT NOT NULL
);
CREATE TABLE places (
    agent TEXT PRIMARY KEY,
    organisation TEXT NOT NULL,
    project TEXT NOT NULL,
    environment TEXT NOT NULL
);
CREATE TABLE rules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    principal TEXT NOT NULL,
    effect TEXT NOT NULL,
    verb TEXT NOT NULL,
    organisation TEXT NOT NULL,
    project TEXT,
    environment TEXT,
    host TEXT,
    resource TEXT,
    not_before INTEGER,
    expires_at INTEGER
);
";

pub(crate) const ADD_EXPIRY: &str = "ALTER TABLE enrolments ADD COLUMN expires_at INTEGER";

pub(crate) const ADD_REPLACES: &str = "ALTER TABLE enrolments ADD COLUMN replaces BLOB";

pub(crate) const ADD_HEARTBEATS: &str = "
CREATE TABLE heartbeats (
    agent TEXT PRIMARY KEY,
    seen_at INTEGER NOT NULL,
    inventory TEXT NOT NULL
);
";

pub(crate) const ADD_OPERATORS: &str = "
CREATE TABLE operators (
    fingerprint BLOB PRIMARY KEY,
    principal TEXT NOT NULL,
    expires_at INTEGER NOT NULL
);
";

/// From where an operator may call: anywhere without it.
pub(crate) const ADD_NETWORKS: &str = "ALTER TABLE operators ADD COLUMN networks TEXT";

pub(crate) const ADD_MEMBERS: &str = "
CREATE TABLE members (
    organisation TEXT NOT NULL,
    team TEXT NOT NULL,
    principal TEXT NOT NULL,
    PRIMARY KEY (organisation, team, principal)
);
";

pub(crate) const ADD_BOARDS: &str = "
CREATE TABLE boards (
    principal TEXT NOT NULL,
    name TEXT NOT NULL,
    text TEXT NOT NULL,
    PRIMARY KEY (principal, name)
);
";

/// When an agent last called, and what it said its host was.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Seen {
    pub agent: String,
    pub seen_at: u64,
    pub inventory: String,
}

/// Where an agent's host belongs, for the access rules.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Place {
    pub organisation: String,
    pub project: String,
    pub environment: String,
}

const EFFECTS: [(Effect, &str); 2] = [(Effect::Allow, "allow"), (Effect::Deny, "deny")];
const VERBS: [(Verb, &str); 7] = [
    (Verb::Read, "read"),
    (Verb::ReadSecret, "read_secret"),
    (Verb::Plan, "plan"),
    (Verb::Deploy, "deploy"),
    (Verb::Rollback, "rollback"),
    (Verb::Approve, "approve"),
    (Verb::Grant, "grant"),
];

fn word<T: Copy + PartialEq>(
    table: &[(T, &'static str)],
    value: T,
) -> Result<&'static str, StoreError> {
    table
        .iter()
        .find_map(|(v, name)| (*v == value).then_some(*name))
        .ok_or(StoreError::UnreadableRule)
}

fn value<T: Copy>(table: &[(T, &str)], word: &str) -> Result<T, StoreError> {
    table
        .iter()
        .find_map(|(v, name)| (*name == word).then_some(*v))
        .ok_or(StoreError::UnreadableRule)
}

/// A date is never silently dropped or wrapped: that would widen a right.
fn stored(at: Option<u64>) -> Result<Option<i64>, StoreError> {
    at.map(|at| i64::try_from(at).map_err(|_| StoreError::UnreadableRule))
        .transpose()
}

fn read(at: Option<i64>) -> Result<Option<u64>, StoreError> {
    at.map(|at| u64::try_from(at).map_err(|_| StoreError::UnreadableRule))
        .transpose()
}

impl Store {
    pub fn enrol(&mut self, fingerprint: &[u8], agent: &str) -> Result<(), StoreError> {
        if fingerprint.is_empty() || agent.is_empty() {
            return Err(StoreError::EmptyField);
        }
        self.connection.execute(
            "INSERT INTO enrolments (fingerprint, agent) VALUES (?1, ?2)
             ON CONFLICT (fingerprint) DO UPDATE SET agent = excluded.agent, expires_at = NULL",
            params![fingerprint, agent],
        )?;
        Ok(())
    }

    /// An enrolment that ends by itself at `expires_at`.
    pub fn enrol_until(
        &mut self,
        fingerprint: &[u8],
        agent: &str,
        expires_at: u64,
    ) -> Result<(), StoreError> {
        let expires_at = stored(Some(expires_at))?;
        let tx = self.write()?;
        tx.execute(
            "INSERT OR REPLACE INTO enrolments (fingerprint, agent, expires_at)
             VALUES (?1, ?2, ?3)",
            params![fingerprint, agent, expires_at],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// An operator's certificate, always with an end. Without networks, it is
    /// good from anywhere.
    pub fn enrol_operator(
        &mut self,
        fingerprint: &[u8],
        principal: &str,
        expires_at: u64,
        networks: Option<&str>,
    ) -> Result<(), StoreError> {
        // A rule for a team is written with its mark: nobody is called like one.
        if fingerprint.is_empty() || principal.is_empty() || team_of(principal).is_some() {
            return Err(StoreError::EmptyField);
        }
        self.connection.execute(
            "INSERT OR REPLACE INTO operators (fingerprint, principal, expires_at, networks)
             VALUES (?1, ?2, ?3, ?4)",
            params![fingerprint, principal, stored(Some(expires_at))?, networks],
        )?;
        Ok(())
    }

    /// The operator this certificate stands for at `now`, and the networks it
    /// is limited to.
    pub fn operator_at(
        &self,
        fingerprint: &[u8],
        now: u64,
    ) -> Result<Option<(String, Option<String>)>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT principal, networks FROM operators WHERE fingerprint = ?1 AND expires_at > ?2",
        )?;
        let mut rows = statement.query(params![fingerprint, stored(Some(now))?])?;
        let found = rows.next()?;
        Ok(found
            .map(|row| Ok::<_, rusqlite::Error>((row.get(0)?, row.get(1)?)))
            .transpose()?)
    }

    /// Their access and what they were allowed go together, so that nobody finds
    /// it again under the same name. What they were denied stays denied.
    pub fn revoke_operator(&mut self, principal: &str) -> Result<(), StoreError> {
        let allowed = word(&EFFECTS, Effect::Allow)?;
        let tx = self.write()?;
        tx.execute("DELETE FROM operators WHERE principal = ?1", [principal])?;
        tx.execute("DELETE FROM members WHERE principal = ?1", [principal])?;
        tx.execute(
            "DELETE FROM rules WHERE principal = ?1 AND effect = ?2",
            params![principal, allowed],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Each operator and when their last certificate ends.
    pub fn operators(&self) -> Result<Vec<(String, u64)>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT principal, MAX(expires_at) FROM operators
             GROUP BY principal ORDER BY principal",
        )?;
        let mut rows = statement.query([])?;
        let mut operators = Vec::new();
        while let Some(row) = rows.next()? {
            operators.push((row.get(0)?, read(row.get(1)?)?.unwrap_or_default()));
        }
        Ok(operators)
    }

    /// Enrolled agents that have never called.
    pub fn enrolled_agents(&self) -> Result<Vec<String>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT DISTINCT agent FROM enrolments ORDER BY agent")?;
        let agents = statement
            .query_map([], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(agents)
    }

    pub fn never_seen(&self) -> Result<Vec<String>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT DISTINCT agent FROM enrolments
             WHERE agent NOT IN (SELECT agent FROM heartbeats) ORDER BY agent",
        )?;
        let agents = statement
            .query_map([], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(agents)
    }

    pub fn places(&self) -> Result<Vec<(String, Place)>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT agent, organisation, project, environment FROM places ORDER BY agent",
        )?;
        let mut rows = statement.query([])?;
        let mut places = Vec::new();
        while let Some(row) = rows.next()? {
            let place = Place {
                organisation: row.get(1)?,
                project: row.get(2)?,
                environment: row.get(3)?,
            };
            places.push((row.get(0)?, place));
        }
        Ok(places)
    }

    /// Whether this agent was ever enrolled or heard from.
    pub fn known(&self, agent: &str) -> Result<bool, StoreError> {
        let count: i64 = self.connection.query_row(
            "SELECT (SELECT COUNT(*) FROM enrolments WHERE agent = ?1)
                  + (SELECT COUNT(*) FROM heartbeats WHERE agent = ?1)",
            [agent],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    /// The agent this certificate stands for at `now`.
    pub fn enrolled_at(&self, fingerprint: &[u8], now: u64) -> Result<Option<String>, StoreError> {
        let now = stored(Some(now))?;
        let mut statement = self.connection.prepare(
            "SELECT agent FROM enrolments
             WHERE fingerprint = ?1 AND (expires_at IS NULL OR expires_at > ?2)",
        )?;
        let mut rows = statement.query(params![fingerprint, now])?;
        Ok(rows.next()?.map(|row| row.get(0)).transpose()?)
    }

    /// When this certificate's enrolment ends, if it ends by itself.
    pub fn expiry_of(&self, fingerprint: &[u8]) -> Result<Option<u64>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT expires_at FROM enrolments WHERE fingerprint = ?1")?;
        let mut rows = statement.query([fingerprint])?;
        let at = rows.next()?.map(|row| row.get(0)).transpose()?;
        read(at.flatten())
    }

    /// Register `next` as the successor of `current`, which keeps working until
    /// `next` is used. A successor never used is dropped by the following one.
    /// `false` if `current` is not enrolled for this agent.
    pub fn renew(
        &mut self,
        current: &[u8],
        next: &[u8],
        agent: &str,
        expires_at: u64,
    ) -> Result<bool, StoreError> {
        let expires_at = stored(Some(expires_at))?;
        let tx = self.write()?;
        let known: i64 = tx.query_row(
            "SELECT COUNT(*) FROM enrolments WHERE fingerprint = ?1 AND agent = ?2",
            params![current, agent],
            |row| row.get(0),
        )?;
        if known == 0 {
            return Ok(false);
        }
        tx.execute("DELETE FROM enrolments WHERE replaces = ?1", [current])?;
        tx.execute(
            "INSERT INTO enrolments (fingerprint, agent, expires_at, replaces)
             VALUES (?1, ?2, ?3, ?4)",
            params![next, agent, expires_at, current],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// The certificate was used: the one it replaces is retired.
    pub fn settle(&mut self, fingerprint: &[u8]) -> Result<(), StoreError> {
        let tx = self.write()?;
        tx.execute(
            "DELETE FROM enrolments WHERE fingerprint =
                 (SELECT replaces FROM enrolments WHERE fingerprint = ?1)",
            [fingerprint],
        )?;
        tx.execute(
            "UPDATE enrolments SET replaces = NULL WHERE fingerprint = ?1",
            [fingerprint],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn heartbeat(&mut self, agent: &str, at: u64, inventory: &str) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT OR REPLACE INTO heartbeats (agent, seen_at, inventory) VALUES (?1, ?2, ?3)",
            params![agent, stored(Some(at))?, inventory],
        )?;
        Ok(())
    }

    /// When this agent last called.
    pub fn seen_at(&self, agent: &str) -> Result<Option<u64>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT seen_at FROM heartbeats WHERE agent = ?1")?;
        let mut rows = statement.query([agent])?;
        let at = rows.next()?.map(|row| row.get(0)).transpose()?;
        read(at)
    }

    pub fn heartbeats(&self) -> Result<Vec<Seen>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT agent, seen_at, inventory FROM heartbeats ORDER BY agent")?;
        let mut rows = statement.query([])?;
        let mut seen = Vec::new();
        while let Some(row) = rows.next()? {
            seen.push(Seen {
                agent: row.get(0)?,
                seen_at: read(row.get(1)?)?.unwrap_or_default(),
                inventory: row.get(2)?,
            });
        }
        Ok(seen)
    }

    /// Remove every rule equal to this one; returns how many.
    pub fn remove_rule(&mut self, rule: &Rule) -> Result<usize, StoreError> {
        let removed = self.connection.execute(
            "DELETE FROM rules WHERE principal = ?1 AND effect = ?2 AND verb = ?3
                 AND organisation = ?4 AND project IS ?5 AND environment IS ?6
                 AND host IS ?7 AND resource IS ?8 AND not_before IS ?9 AND expires_at IS ?10",
            params![
                rule.principal,
                word(&EFFECTS, rule.effect)?,
                word(&VERBS, rule.verb)?,
                rule.scope.organisation,
                rule.scope.project,
                rule.scope.environment,
                rule.scope.host,
                rule.scope.resource,
                stored(rule.not_before)?,
                stored(rule.expires_at)?,
            ],
        )?;
        Ok(removed)
    }

    /// Forget every certificate of this agent.
    pub fn revoke(&mut self, agent: &str) -> Result<(), StoreError> {
        // Its report will be refused: what it was doing can only be observed.
        for job in self.all_running()? {
            if job.target == agent {
                self.advance(job.id, nidril_core::job::JobState::Unknown)?;
            }
        }
        self.connection
            .execute("DELETE FROM enrolments WHERE agent = ?1", [agent])?;
        self.connection
            .execute("DELETE FROM heartbeats WHERE agent = ?1", [agent])?;
        self.connection
            .execute("DELETE FROM flaws WHERE agent = ?1", [agent])?;
        for table in ["applications", "service_titles"] {
            self.connection
                .execute(&format!("DELETE FROM {table} WHERE agent = ?1"), [agent])?;
        }
        Ok(())
    }

    pub fn enrolled(&self, fingerprint: &[u8]) -> Result<Option<String>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT agent FROM enrolments WHERE fingerprint = ?1")?;
        let mut rows = statement.query([fingerprint])?;
        Ok(rows.next()?.map(|row| row.get(0)).transpose()?)
    }

    pub fn place(&mut self, agent: &str, place: &Place) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT OR REPLACE INTO places (agent, organisation, project, environment)
             VALUES (?1, ?2, ?3, ?4)",
            params![agent, place.organisation, place.project, place.environment],
        )?;
        Ok(())
    }

    pub fn place_of(&self, agent: &str) -> Result<Option<Place>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT organisation, project, environment FROM places WHERE agent = ?1")?;
        let mut rows = statement.query([agent])?;
        let place = rows.next()?.map(|row| {
            Ok::<_, rusqlite::Error>(Place {
                organisation: row.get(0)?,
                project: row.get(1)?,
                environment: row.get(2)?,
            })
        });
        Ok(place.transpose()?)
    }

    pub fn add_rule(&mut self, rule: &Rule) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO rules (principal, effect, verb, organisation, project, environment,
                                host, resource, not_before, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                rule.principal,
                word(&EFFECTS, rule.effect)?,
                word(&VERBS, rule.verb)?,
                rule.scope.organisation,
                rule.scope.project,
                rule.scope.environment,
                rule.scope.host,
                rule.scope.resource,
                stored(rule.not_before)?,
                stored(rule.expires_at)?,
            ],
        )?;
        Ok(())
    }

    /// Returns whether it was not one already.
    /// Keep a board of somebody under its name, unless they already have that many.
    pub fn keep_board(
        &mut self,
        principal: &str,
        name: &str,
        text: &str,
        most: usize,
    ) -> Result<bool, StoreError> {
        let kept = self.connection.execute(
            "INSERT INTO boards (principal, name, text)
             SELECT ?1, ?2, ?3
             WHERE (SELECT count(*) FROM boards WHERE principal = ?1 AND name <> ?2) < ?4
             ON CONFLICT (principal, name) DO UPDATE SET text = excluded.text",
            params![principal, name, text, most as i64],
        )?;
        Ok(kept > 0)
    }

    pub fn drop_board(&mut self, principal: &str, name: &str) -> Result<bool, StoreError> {
        let dropped = self.connection.execute(
            "DELETE FROM boards WHERE principal = ?1 AND name = ?2",
            params![principal, name],
        )?;
        Ok(dropped > 0)
    }

    /// The boards of somebody, as they were kept, by name.
    pub fn boards(&self, principal: &str) -> Result<Vec<String>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT text FROM boards WHERE principal = ?1 ORDER BY name")?;
        let boards = statement.query_map([principal], |row| row.get(0))?;
        Ok(boards.collect::<Result<_, _>>()?)
    }

    pub fn add_member(&mut self, member: &Member) -> Result<bool, StoreError> {
        let added = self.connection.execute(
            "INSERT OR IGNORE INTO members (organisation, team, principal) VALUES (?1, ?2, ?3)",
            params![member.organisation, member.team, member.principal],
        )?;
        Ok(added > 0)
    }

    pub fn remove_member(&mut self, member: &Member) -> Result<bool, StoreError> {
        let removed = self.connection.execute(
            "DELETE FROM members WHERE organisation = ?1 AND team = ?2 AND principal = ?3",
            params![member.organisation, member.team, member.principal],
        )?;
        Ok(removed > 0)
    }

    pub fn members(&self) -> Result<Vec<Member>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT organisation, team, principal FROM members
             ORDER BY organisation, team, principal",
        )?;
        let members = statement.query_map([], |row| {
            Ok(Member {
                organisation: row.get(0)?,
                team: row.get(1)?,
                principal: row.get(2)?,
            })
        })?;
        Ok(members.collect::<Result<_, _>>()?)
    }

    /// The rules as they were written, those for a team included.
    pub fn rules(&self) -> Result<Vec<Rule>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT principal, effect, verb, organisation, project, environment, host,
                    resource, not_before, expires_at FROM rules ORDER BY id",
        )?;
        let mut rows = statement.query([])?;
        let mut rules = Vec::new();
        while let Some(row) = rows.next()? {
            let text = |i: usize| {
                row.get::<_, String>(i).map_err(|e| match e {
                    rusqlite::Error::InvalidColumnType(_, _, Type::Null) => {
                        StoreError::UnreadableRule
                    }
                    e => e.into(),
                })
            };
            rules.push(Rule {
                principal: text(0)?,
                effect: value(&EFFECTS, &text(1)?)?,
                verb: value(&VERBS, &text(2)?)?,
                scope: Scope {
                    organisation: text(3)?,
                    project: row.get(4)?,
                    environment: row.get(5)?,
                    host: row.get(6)?,
                    resource: row.get(7)?,
                },
                not_before: read(row.get(8)?)?,
                expires_at: read(row.get(9)?)?,
            });
        }
        Ok(rules)
    }
}
