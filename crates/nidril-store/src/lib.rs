//! Durable job state on SQLite. The database itself keeps one active job per
//! target; a job in doubt stays active until it is reconciled.

mod error;
mod trail;
pub use trail::{Entry, Trail};
mod flaws;
mod fleet;
mod places;

pub use error::StoreError;
pub use flaws::{Accepted, Flaw, Scan};
pub use fleet::{Place, Seen};
pub use places::Title;

use nidril_core::job::{JobState, Observation};
use rusqlite::{
    params, Connection, ErrorCode, OpenFlags, OptionalExtension, Transaction, TransactionBehavior,
};
use std::{path::Path, time::Duration};

pub const SCHEMA_VERSION: i64 = 17;

const ADD_AUDIT: &str = "
CREATE TABLE audit (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at INTEGER NOT NULL DEFAULT (unixepoch()),
    actor TEXT NOT NULL,
    verb TEXT NOT NULL,
    target TEXT NOT NULL,
    resource TEXT NOT NULL,
    reference TEXT NOT NULL,
    allowed INTEGER NOT NULL
);
";

const ADD_ACTION: &str = "ALTER TABLE jobs ADD COLUMN action TEXT NOT NULL DEFAULT 'diagnose'";

const ADD_ATTEMPTS: &str = "
ALTER TABLE jobs ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0;
ALTER TABLE jobs ADD COLUMN ready_at INTEGER NOT NULL DEFAULT 0;
ALTER TABLE jobs ADD COLUMN output TEXT;
CREATE INDEX transitions_by_job ON transitions (job);
";

const ADD_APPROVAL: &str = "
ALTER TABLE jobs ADD COLUMN author TEXT NOT NULL DEFAULT 'local';
CREATE TABLE protected (
    organisation TEXT NOT NULL,
    environment TEXT NOT NULL,
    PRIMARY KEY (organisation, environment)
);
";

const ADD_APPROVED: &str = "ALTER TABLE jobs ADD COLUMN approved TEXT";

const SCHEMA: &str = "
CREATE TABLE jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    target TEXT NOT NULL,
    idempotency_key TEXT NOT NULL UNIQUE,
    state TEXT NOT NULL,
    cancel_requested INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX one_active_job_per_target ON jobs (target)
    WHERE state IN ('running', 'unknown');
CREATE TABLE transitions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    job INTEGER NOT NULL REFERENCES jobs (id),
    state TEXT NOT NULL,
    at INTEGER NOT NULL DEFAULT (unixepoch())
);
";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Job {
    pub id: i64,
    pub target: String,
    pub key: String,
    pub state: JobState,
    pub action: String,
    /// Attempts that failed and were put back in the queue.
    pub attempts: u32,
    /// Who first asked. `local` is the controller's own host.
    pub author: String,
}

/// Who asked for what, and what was decided.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Decision {
    pub actor: String,
    pub verb: String,
    pub target: String,
    pub resource: String,
    /// The request key, or the job acted on.
    pub reference: String,
    pub allowed: bool,
    /// Set by the store when it records; ignored on the way in.
    pub at: u64,
}

/// What a database file holds, read without changing it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Condition {
    pub schema: i64,
    pub sound: bool,
}

/// The job for a request, and whether this request created it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Submission {
    pub job: Job,
    pub created: bool,
}

pub struct Store {
    connection: Connection,
}

impl Store {
    /// Open or create the store. A schema from a newer release is refused
    /// before anything is written.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        let version = version(&connection)?;
        if version > SCHEMA_VERSION {
            return Err(StoreError::NewerSchema(version));
        }
        use_write_ahead_log(&connection)?;
        connection.pragma_update(None, "synchronous", "FULL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut connection)?;
        Ok(Self { connection })
    }

    pub fn inspect(path: &Path) -> Result<Condition, StoreError> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        let verdict: String =
            connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        Ok(Condition {
            schema: version(&connection)?,
            sound: verdict == "ok",
        })
    }

    /// A consistent copy of everything committed, while others keep writing.
    /// The destination must not exist.
    pub fn snapshot(&self, to: &Path) -> Result<(), StoreError> {
        let to = to.to_str().ok_or(StoreError::EmptyField)?;
        self.connection.execute("VACUUM INTO ?1", [to])?;
        Ok(())
    }

    /// A restored file is the past: nothing left unfinished in it is run on
    /// its own. What was running is in doubt, the rest is cancelled.
    pub fn settle_restored(&mut self) -> Result<usize, StoreError> {
        let ids = self
            .connection
            .prepare("SELECT id FROM jobs ORDER BY id")?
            .query_map([], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut settled = 0;
        for id in ids {
            let state = self.job(id)?.state;
            let next = match state {
                JobState::Running => JobState::Unknown,
                JobState::Unknown => continue,
                done if done.is_final() => continue,
                _ => JobState::Cancelled,
            };
            self.advance(id, next)?;
            settled += 1;
        }
        Ok(settled)
    }

    /// Record a request once: the same key returns the job it already made.
    pub fn submit(&mut self, target: &str, key: &str) -> Result<Submission, StoreError> {
        self.submit_action(target, key, "diagnose")
    }

    pub fn submit_action(
        &mut self,
        target: &str,
        key: &str,
        action: &str,
    ) -> Result<Submission, StoreError> {
        self.submit_by(target, key, action, "local")
    }

    pub fn submit_by(
        &mut self,
        target: &str,
        key: &str,
        action: &str,
        author: &str,
    ) -> Result<Submission, StoreError> {
        self.submit_creating(target, key, action, author, None)
    }

    /// With the application the action creates: the quotas of its place are
    /// checked in the same write, so that two requests never share the last room.
    pub fn submit_creating(
        &mut self,
        target: &str,
        key: &str,
        action: &str,
        author: &str,
        application: Option<&str>,
    ) -> Result<Submission, StoreError> {
        if target.is_empty() || key.is_empty() || action.is_empty() {
            return Err(StoreError::EmptyField);
        }
        let tx = self.write()?;
        let existing = tx
            .query_row(
                "SELECT id FROM jobs WHERE idempotency_key = ?1",
                [key],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        let (id, created) = match existing {
            Some(id) => (id, false),
            None => {
                let state = name(JobState::Requested);
                tx.execute(
                    "INSERT INTO jobs (target, idempotency_key, state, action, author)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![target, key, state, action, author],
                )?;
                let id = tx.last_insert_rowid();
                record(&tx, id, state)?;
                if let Some(application) = application {
                    if let Some(place) = places::excess(&tx, target, application, id)? {
                        return Err(StoreError::OverQuota(place));
                    }
                    places::claim(&tx, target, application, id)?;
                }
                (id, true)
            }
        };
        let job = load(&tx, id)?;
        if job.target != target || job.action != action {
            return Err(StoreError::KeyReused(key.into()));
        }
        tx.commit()?;
        Ok(Submission { job, created })
    }

    pub fn job(&self, id: i64) -> Result<Job, StoreError> {
        load(&self.connection, id)
    }

    /// The newest jobs first, at most `limit`.
    pub fn jobs(&self, limit: usize) -> Result<Vec<Job>, StoreError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let ids = self
            .connection
            .prepare("SELECT id FROM jobs ORDER BY id DESC LIMIT ?1")?
            .query_map([limit], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        ids.into_iter().map(|id| self.job(id)).collect()
    }

    /// The newest jobs older than `before`, newest first.
    pub fn jobs_before(&self, before: i64, limit: usize) -> Result<Vec<Job>, StoreError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let ids = self
            .connection
            .prepare("SELECT id FROM jobs WHERE id < ?1 ORDER BY id DESC LIMIT ?2")?
            .query_map([before, limit], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        ids.into_iter().map(|id| self.job(id)).collect()
    }

    /// Erase the jobs of this target that ended that many seconds ago, among those
    /// whose action looks like `pattern`. For readings repeated every few seconds:
    /// each one only has a meaning until the next.
    pub fn forget(&mut self, target: &str, pattern: &str, age: u64) -> Result<usize, StoreError> {
        let age = i64::try_from(age).unwrap_or(i64::MAX);
        let tx = self.write()?;
        let old = "SELECT id FROM jobs WHERE target = ?1 AND action GLOB ?2
             AND state IN ('succeeded', 'failed', 'cancelled')
             AND (SELECT MAX(at) FROM transitions WHERE job = jobs.id) <= unixepoch() - ?3";
        let ids = tx
            .prepare(old)?
            .query_map(params![target, pattern, age], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        for id in &ids {
            tx.execute("DELETE FROM transitions WHERE job = ?1", [id])?;
            tx.execute("DELETE FROM jobs WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(ids.len())
    }

    /// The job running on this target, if any.
    pub fn running(&self, target: &str) -> Result<Option<Job>, StoreError> {
        let id = self
            .connection
            .query_row(
                "SELECT id FROM jobs WHERE target = ?1 AND state = ?2",
                params![target, name(JobState::Running)],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        id.map(|id| self.job(id)).transpose()
    }

    /// The oldest job waiting for this target.
    pub fn next_queued(&self, target: &str) -> Result<Option<Job>, StoreError> {
        let id = self
            .connection
            .query_row(
                "SELECT id FROM jobs WHERE target = ?1 AND state = ?2 AND ready_at <= unixepoch()
                 ORDER BY id LIMIT 1",
                params![target, name(JobState::Queued)],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        id.map(|id| self.job(id)).transpose()
    }

    /// What the last attempt answered, or why the job was given up.
    pub fn set_output(&mut self, id: i64, output: &str) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE jobs SET output = ?1 WHERE id = ?2",
            params![output, id],
        )?;
        Ok(())
    }

    pub fn output(&self, id: i64) -> Result<Option<String>, StoreError> {
        let output = self
            .connection
            .query_row("SELECT output FROM jobs WHERE id = ?1", [id], |row| {
                row.get::<_, Option<String>>(0)
            })
            .optional()?;
        Ok(output.flatten())
    }

    /// Queue a failed attempt again, not before `delay` seconds from now.
    pub fn requeue(&mut self, id: i64, delay: u64) -> Result<Job, StoreError> {
        let delay = i64::try_from(delay).unwrap_or(i64::MAX / 2);
        let tx = self.write()?;
        let job = load(&tx, id)?;
        let next = job.state.retry()?;
        tx.execute(
            "UPDATE jobs SET attempts = attempts + 1, ready_at = unixepoch() + ?1 WHERE id = ?2",
            params![delay, id],
        )?;
        let mut job = set(&tx, job, next)?;
        job.attempts += 1;
        tx.commit()?;
        Ok(job)
    }

    /// Every job being run right now.
    pub fn all_running(&self) -> Result<Vec<Job>, StoreError> {
        self.listed(
            "SELECT id FROM jobs WHERE state = ?1",
            params![name(JobState::Running)],
        )
    }

    /// Jobs whose latest start is `age` seconds old or more and that still run.
    pub fn running_for(&self, age: u64) -> Result<Vec<Job>, StoreError> {
        let age = i64::try_from(age).unwrap_or(i64::MAX / 2);
        self.listed(
            "SELECT id FROM jobs WHERE state = ?1 AND
                 (SELECT MAX(at) FROM transitions WHERE job = jobs.id) <= unixepoch() - ?2",
            params![name(JobState::Running), age],
        )
    }

    /// Jobs still queued that were asked for `age` seconds ago or more.
    pub fn queued_for(&self, age: u64) -> Result<Vec<Job>, StoreError> {
        let age = i64::try_from(age).unwrap_or(i64::MAX / 2);
        self.listed(
            "SELECT id FROM jobs WHERE state = ?1 AND
                 (SELECT MIN(at) FROM transitions WHERE job = jobs.id) <= unixepoch() - ?2",
            params![name(JobState::Queued), age],
        )
    }

    /// Every state a job went through, and when, in seconds.
    pub fn times(&self, id: i64) -> Result<Vec<(JobState, i64)>, StoreError> {
        let rows = self
            .connection
            .prepare("SELECT state, at FROM transitions WHERE job = ?1 ORDER BY id")?
            .query_map(params![id], |row| {
                Ok((row.get::<_, String>(0)?, row.get(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows
            .into_iter()
            .filter_map(|(word, at)| {
                let (state, _) = NAMES.iter().find(|(_, name)| *name == word)?;
                Some((*state, at))
            })
            .collect())
    }

    fn listed(&self, query: &str, values: impl rusqlite::Params) -> Result<Vec<Job>, StoreError> {
        let ids = self
            .connection
            .prepare(query)?
            .query_map(values, |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        ids.into_iter().map(|id| self.job(id)).collect()
    }

    pub fn advance(&mut self, id: i64, to: JobState) -> Result<Job, StoreError> {
        let tx = self.write()?;
        let job = load(&tx, id)?;
        let next = job.state.advance(to)?;
        let job = set(&tx, job, next)?;
        tx.commit()?;
        Ok(job)
    }

    pub fn reconcile(&mut self, id: i64, observed: Observation) -> Result<Job, StoreError> {
        let tx = self.write()?;
        let job = load(&tx, id)?;
        let next = job.state.reconcile(observed)?;
        let job = set(&tx, job, next)?;
        tx.commit()?;
        Ok(job)
    }

    /// Cancel now when nothing has started. Running work is only flagged: its
    /// worker cancels at a safe point. A finished or doubtful job is refused.
    pub fn request_cancel(&mut self, id: i64) -> Result<Job, StoreError> {
        let tx = self.write()?;
        let job = load(&tx, id)?;
        let job = if job.state == JobState::Running {
            tx.execute("UPDATE jobs SET cancel_requested = 1 WHERE id = ?1", [id])?;
            job
        } else {
            let next = job.state.advance(JobState::Cancelled)?;
            set(&tx, job, next)?
        };
        tx.commit()?;
        Ok(job)
    }

    pub fn cancel_requested(&self, id: i64) -> Result<bool, StoreError> {
        let flag = self
            .connection
            .query_row(
                "SELECT cancel_requested FROM jobs WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        flag.ok_or(StoreError::UnknownJob(id))
    }

    /// Call once when the workers are known to be gone, such as at startup.
    /// Running jobs become `Unknown`; returns how many.
    pub fn recover(&mut self) -> Result<usize, StoreError> {
        let tx = self.write()?;
        let ids = tx
            .prepare("SELECT id FROM jobs WHERE state = ?1")?
            .query_map([name(JobState::Running)], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        for id in &ids {
            let job = load(&tx, *id)?;
            let next = job.state.worker_lost();
            set(&tx, job, next)?;
        }
        tx.commit()?;
        Ok(ids.len())
    }

    /// Queue a waiting job, keeping the digest of the plan that was approved.
    pub fn approve(&mut self, id: i64, digest: &str) -> Result<Job, StoreError> {
        let tx = self.write()?;
        let job = load(&tx, id)?;
        let next = job.state.advance(JobState::Queued)?;
        tx.execute(
            "UPDATE jobs SET approved = ?1 WHERE id = ?2",
            params![digest, id],
        )?;
        let job = set(&tx, job, next)?;
        tx.commit()?;
        Ok(job)
    }

    pub fn approved(&self, id: i64) -> Result<Option<String>, StoreError> {
        let digest = self
            .connection
            .query_row("SELECT approved FROM jobs WHERE id = ?1", [id], |row| {
                row.get::<_, Option<String>>(0)
            })
            .optional()?;
        Ok(digest.flatten())
    }

    /// Changes to a protected environment wait for someone to approve them.
    pub fn protect(
        &mut self,
        organisation: &str,
        environment: &str,
        protected: bool,
    ) -> Result<(), StoreError> {
        let sql = if protected {
            "INSERT OR IGNORE INTO protected (organisation, environment) VALUES (?1, ?2)"
        } else {
            "DELETE FROM protected WHERE organisation = ?1 AND environment = ?2"
        };
        self.connection
            .execute(sql, params![organisation, environment])?;
        Ok(())
    }

    pub fn is_protected(&self, organisation: &str, environment: &str) -> Result<bool, StoreError> {
        let found = self.connection.query_row(
            "SELECT COUNT(*) FROM protected WHERE organisation = ?1 AND environment = ?2",
            params![organisation, environment],
            |row| row.get::<_, i64>(0),
        )?;
        Ok(found > 0)
    }

    /// Every decision, oldest first.
    pub fn decisions(&self) -> Result<Vec<Decision>, StoreError> {
        let decisions = self
            .connection
            .prepare(
                "SELECT actor, verb, target, resource, reference, allowed, at FROM audit ORDER BY id",
            )?
            .query_map([], |row| {
                Ok(Decision {
                    actor: row.get(0)?,
                    verb: row.get(1)?,
                    target: row.get(2)?,
                    resource: row.get(3)?,
                    reference: row.get(4)?,
                    allowed: row.get(5)?,
                    at: u64::try_from(row.get::<_, i64>(6)?).unwrap_or_default(),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(decisions)
    }

    fn write(&mut self) -> Result<Transaction<'_>, StoreError> {
        Ok(self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }
}

fn version(connection: &Connection) -> Result<i64, StoreError> {
    Ok(connection.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

/// Two openers of a new database race for this switch, and SQLite answers the
/// loser at once instead of waiting: wait for it here.
fn use_write_ahead_log(connection: &Connection) -> Result<(), StoreError> {
    let started = std::time::Instant::now();
    loop {
        match connection.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(())) {
            Err(e)
                if matches!(
                    e.sqlite_error_code(),
                    Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
                ) && started.elapsed() < Duration::from_secs(5) =>
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            done => return Ok(done?),
        }
    }
}

fn migrate(connection: &mut Connection) -> Result<(), StoreError> {
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let from = version(&tx)?;
    if from == 0 {
        tx.execute_batch(SCHEMA)?;
    }
    if from < 2 {
        tx.execute_batch(ADD_ACTION)?;
    }
    if from < 3 {
        tx.execute_batch(ADD_AUDIT)?;
    }
    if from < 4 {
        tx.execute_batch(fleet::ADD_FLEET)?;
    }
    if from < 5 {
        tx.execute_batch(fleet::ADD_EXPIRY)?;
    }
    if from < 6 {
        tx.execute_batch(fleet::ADD_REPLACES)?;
    }
    if from < 7 {
        tx.execute_batch(fleet::ADD_HEARTBEATS)?;
    }
    if from < 8 {
        tx.execute_batch(fleet::ADD_OPERATORS)?;
    }
    if from < 9 {
        tx.execute_batch(ADD_ATTEMPTS)?;
    }
    if from < 10 {
        tx.execute_batch(ADD_APPROVAL)?;
    }
    if from < 11 {
        tx.execute_batch(ADD_APPROVED)?;
    }
    if from < 12 {
        tx.execute_batch("ALTER TABLE audit ADD COLUMN seal TEXT NOT NULL DEFAULT ''")?;
        trail::seal_all(&tx)?;
    }
    if from < 13 {
        tx.execute_batch(fleet::ADD_MEMBERS)?;
    }
    if from < 14 {
        tx.execute_batch(fleet::ADD_BOARDS)?;
    }
    if from < 15 {
        tx.execute_batch(fleet::ADD_NETWORKS)?;
    }
    if from < 16 {
        tx.execute_batch(flaws::ADD_FLAWS)?;
    }
    if from < 17 {
        tx.execute_batch(places::ADD_PLACES)?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    tx.commit()?;
    Ok(())
}

fn load(connection: &Connection, id: i64) -> Result<Job, StoreError> {
    let row = connection
        .query_row(
            "SELECT target, idempotency_key, state, action, attempts, author
             FROM jobs WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, u32>(4)?,
                    row.get::<_, String>(5)?,
                ))
            },
        )
        .optional()?;
    let (target, key, state, action, attempts, author) = row.ok_or(StoreError::UnknownJob(id))?;
    Ok(Job {
        id,
        target,
        key,
        state: parse(&state)?,
        action,
        attempts,
        author,
    })
}

fn set(tx: &Transaction<'_>, job: Job, next: JobState) -> Result<Job, StoreError> {
    let changed = tx.execute(
        "UPDATE jobs SET state = ?1 WHERE id = ?2",
        params![name(next), job.id],
    );
    match changed {
        Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == ErrorCode::ConstraintViolation => {
            return Err(StoreError::TargetBusy(job.target));
        }
        other => other?,
    };
    record(tx, job.id, name(next))?;
    Ok(Job { state: next, ..job })
}

fn record(tx: &Transaction<'_>, job: i64, state: &str) -> Result<(), StoreError> {
    tx.execute(
        "INSERT INTO transitions (job, state) VALUES (?1, ?2)",
        params![job, state],
    )?;
    Ok(())
}

const NAMES: [(JobState, &str); 9] = [
    (JobState::Requested, "requested"),
    (JobState::Planned, "planned"),
    (JobState::AwaitingApproval, "awaiting_approval"),
    (JobState::Queued, "queued"),
    (JobState::Running, "running"),
    (JobState::Succeeded, "succeeded"),
    (JobState::Failed, "failed"),
    (JobState::Cancelled, "cancelled"),
    (JobState::Unknown, "unknown"),
];

fn name(state: JobState) -> &'static str {
    match state {
        JobState::Requested => NAMES[0].1,
        JobState::Planned => NAMES[1].1,
        JobState::AwaitingApproval => NAMES[2].1,
        JobState::Queued => NAMES[3].1,
        JobState::Running => NAMES[4].1,
        JobState::Succeeded => NAMES[5].1,
        JobState::Failed => NAMES[6].1,
        JobState::Cancelled => NAMES[7].1,
        JobState::Unknown => NAMES[8].1,
    }
}

fn parse(text: &str) -> Result<JobState, StoreError> {
    NAMES
        .iter()
        .find(|(_, candidate)| *candidate == text)
        .map(|(state, _)| *state)
        .ok_or_else(|| StoreError::UnknownState(text.into()))
}
