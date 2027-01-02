//! What becomes of each known flaw: where its correction stands and who is in
//! charge. What the scans find and what the hosts decided come from their own
//! answers; only the follow-up is written here.

use crate::{Store, StoreError};
use rusqlite::{params, OptionalExtension, Row};

pub(crate) const ADD_FLAWS: &str = "
CREATE TABLE flaws (
    agent TEXT NOT NULL,
    application TEXT NOT NULL,
    flaw TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'new',
    person TEXT,
    reason TEXT,
    until INTEGER,
    line TEXT NOT NULL,
    exposure TEXT NOT NULL,
    scanned_at INTEGER NOT NULL,
    changed_at INTEGER NOT NULL,
    changed_by TEXT,
    PRIMARY KEY (agent, application, flaw)
);
";

const COLUMNS: &str = "agent, application, flaw, state, person, reason, until, line, exposure,
    scanned_at, changed_at, changed_by";
/// A flaw corrected that long ago is forgotten.
const KEPT: i64 = 90 * 86_400;

/// A flaw of one application of one host, and its follow-up.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Flaw {
    pub agent: String,
    pub application: String,
    pub flaw: String,
    /// The state last written, which a reason hides.
    pub state: String,
    pub person: Option<String>,
    /// Why the host was told that it does not apply, and until when.
    pub reason: Option<String>,
    pub until: Option<i64>,
    /// As the report says it.
    pub line: String,
    pub exposure: String,
    pub scanned_at: i64,
    pub changed_at: i64,
    /// Nobody, when a scan changed it.
    pub changed_by: Option<String>,
}

/// One report of one application, as its host told it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scan {
    pub at: i64,
    pub exposure: String,
    /// A report that was cut does not prove that the rest is corrected.
    pub is_whole: bool,
    /// Each flaw, and the line that tells it.
    pub found: Vec<(String, String)>,
}

/// A flaw that a host was told does not apply.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Accepted {
    pub application: String,
    pub flaw: String,
    pub reason: String,
    pub until: i64,
}

fn flaw(row: &Row<'_>) -> rusqlite::Result<Flaw> {
    Ok(Flaw {
        agent: row.get(0)?,
        application: row.get(1)?,
        flaw: row.get(2)?,
        state: row.get(3)?,
        person: row.get(4)?,
        reason: row.get(5)?,
        until: row.get(6)?,
        line: row.get(7)?,
        exposure: row.get(8)?,
        scanned_at: row.get(9)?,
        changed_at: row.get(10)?,
        changed_by: row.get(11)?,
    })
}

impl Store {
    pub fn flaws(&self) -> Result<Vec<Flaw>, StoreError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {COLUMNS} FROM flaws ORDER BY agent, application, flaw"
        ))?;
        let flaws = statement.query_map([], flaw)?;
        Ok(flaws.collect::<Result<_, _>>()?)
    }

    pub fn flaw(
        &self,
        agent: &str,
        application: &str,
        id: &str,
    ) -> Result<Option<Flaw>, StoreError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM flaws WHERE agent = ?1 AND application = ?2 AND flaw = ?3"
        );
        Ok(self
            .connection
            .query_row(&sql, params![agent, application, id], flaw)
            .optional()?)
    }

    /// What a report finds is followed, what it no longer finds is fixed, and
    /// what it finds again is new again. A report older than the last is ignored.
    pub fn learn_scan(
        &mut self,
        agent: &str,
        application: &str,
        scan: &Scan,
    ) -> Result<(), StoreError> {
        let tx = self.write()?;
        let last: Option<i64> = tx.query_row(
            "SELECT max(scanned_at) FROM flaws WHERE agent = ?1 AND application = ?2",
            params![agent, application],
            |row| row.get(0),
        )?;
        if last.is_some_and(|last| last > scan.at) {
            return Ok(());
        }
        for (id, line) in &scan.found {
            tx.execute(
                "UPDATE flaws SET state = 'new', changed_at = ?4, changed_by = NULL
                 WHERE agent = ?1 AND application = ?2 AND flaw = ?3
                     AND state = 'fixed' AND changed_at < ?4",
                params![agent, application, id, scan.at],
            )?;
            tx.execute(
                "INSERT INTO flaws (agent, application, flaw, line, exposure, scanned_at, changed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
                 ON CONFLICT (agent, application, flaw) DO UPDATE SET
                     line = excluded.line, exposure = excluded.exposure,
                     scanned_at = excluded.scanned_at",
                params![agent, application, id, line, scan.exposure, scan.at],
            )?;
        }
        if scan.is_whole {
            tx.execute(
                "UPDATE flaws SET state = 'fixed', reason = NULL, until = NULL,
                     scanned_at = ?3, changed_at = ?3, changed_by = NULL
                 WHERE agent = ?1 AND application = ?2 AND scanned_at < ?3 AND state <> 'fixed'",
                params![agent, application, scan.at],
            )?;
        }
        tx.execute(
            "DELETE FROM flaws WHERE agent = ?1 AND application = ?2
                 AND state = 'fixed' AND changed_at < ?3",
            params![agent, application, scan.at.saturating_sub(KEPT)],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Every flaw this host holds for not applicable. One it no longer does is
    /// new again: what was known that day has changed, or the time is over.
    pub fn learn_accepted(
        &mut self,
        agent: &str,
        accepted: &[Accepted],
        at: i64,
    ) -> Result<(), StoreError> {
        let tx = self.write()?;
        let held = tx
            .prepare("SELECT application, flaw FROM flaws WHERE agent = ?1 AND reason IS NOT NULL")?
            .query_map([agent], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (application, id) in held {
            let still = |one: &Accepted| one.application == application && one.flaw == id;
            if accepted.iter().any(still) {
                continue;
            }
            tx.execute(
                "UPDATE flaws SET state = 'new', reason = NULL, until = NULL,
                     changed_at = ?4, changed_by = NULL
                 WHERE agent = ?1 AND application = ?2 AND flaw = ?3",
                params![agent, application, id, at],
            )?;
        }
        for one in accepted {
            tx.execute(
                "UPDATE flaws SET reason = ?4, until = ?5
                 WHERE agent = ?1 AND application = ?2 AND flaw = ?3 AND state <> 'fixed'",
                params![agent, one.application, one.flaw, one.reason, one.until],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The host has just been told that a flaw does not apply, or that it does.
    pub fn judge_flaw(
        &mut self,
        agent: &str,
        application: &str,
        id: &str,
        accepted: Option<(&str, i64)>,
        by: &str,
        at: i64,
    ) -> Result<(), StoreError> {
        let (reason, until) = accepted.unzip();
        self.connection.execute(
            "UPDATE flaws SET reason = ?4, until = ?5, changed_at = ?7, changed_by = ?6
             WHERE agent = ?1 AND application = ?2 AND flaw = ?3
                 AND (reason IS NOT NULL OR ?4 IS NOT NULL)",
            params![agent, application, id, reason, until, by, at],
        )?;
        Ok(())
    }

    /// Write where a flaw stands, who is in charge, and who said so.
    /// Returns whether it is still followed.
    pub fn follow_flaw(&mut self, one: &Flaw) -> Result<bool, StoreError> {
        let changed = self.connection.execute(
            "UPDATE flaws SET state = ?4, person = ?5, changed_at = ?6, changed_by = ?7
             WHERE agent = ?1 AND application = ?2 AND flaw = ?3",
            params![
                one.agent,
                one.application,
                one.flaw,
                one.state,
                one.person,
                one.changed_at,
                one.changed_by
            ],
        )?;
        Ok(changed > 0)
    }

    /// Forget the flaws of the applications this host no longer has.
    pub fn keep_flaws_of(
        &mut self,
        agent: &str,
        applications: &[String],
    ) -> Result<(), StoreError> {
        let tx = self.write()?;
        let known = tx
            .prepare("SELECT DISTINCT application FROM flaws WHERE agent = ?1")?
            .query_map([agent], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        for gone in known.iter().filter(|name| !applications.contains(name)) {
            tx.execute(
                "DELETE FROM flaws WHERE agent = ?1 AND application = ?2",
                params![agent, gone],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}
