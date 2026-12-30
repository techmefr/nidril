//! The audit trail: each entry is sealed over the one before it, so a change or
//! a removal in the middle shows. Cutting the end only shows against a head
//! kept somewhere else.

use crate::{Decision, Store, StoreError};
use aws_lc_rs::digest::{digest, SHA256};
use rusqlite::{params, Connection, OptionalExtension};

/// What checking the whole trail found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Trail {
    pub entries: u64,
    /// Seal of the last sound entry, empty for an empty trail.
    pub head: String,
    /// First entry whose seal does not match.
    pub broken: Option<i64>,
    /// Whether the head asked about is still part of the sound trail.
    pub holds: bool,
}

/// A decision with what it led to, for an export.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub id: i64,
    pub decision: Decision,
    pub seal: String,
    /// The approved plan of the job concerned, when there is one.
    pub plan: Option<String>,
    /// Where that job stands.
    pub result: Option<String>,
}

fn seal(previous: &str, id: i64, d: &Decision) -> String {
    let (at, id) = (d.at.to_string(), id.to_string());
    let allowed = if d.allowed { "1" } else { "0" };
    let mut bytes = Vec::new();
    for field in [
        previous,
        &id,
        &at,
        &d.actor,
        &d.verb,
        &d.target,
        &d.resource,
        &d.reference,
        allowed,
    ] {
        bytes.extend_from_slice(&(field.len() as u64).to_le_bytes());
        bytes.extend_from_slice(field.as_bytes());
    }
    digest(&SHA256, &bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn rows(connection: &Connection) -> Result<Vec<(i64, Decision, String)>, StoreError> {
    let rows = connection
        .prepare(
            "SELECT id, actor, verb, target, resource, reference, allowed, at, seal
             FROM audit ORDER BY id",
        )?
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                Decision {
                    actor: row.get(1)?,
                    verb: row.get(2)?,
                    target: row.get(3)?,
                    resource: row.get(4)?,
                    reference: row.get(5)?,
                    allowed: row.get(6)?,
                    at: u64::try_from(row.get::<_, i64>(7)?).unwrap_or_default(),
                },
                row.get::<_, Option<String>>(8)
                    .unwrap_or_default()
                    .unwrap_or_default(),
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Entries written before seals existed are sealed once, on migration.
pub(crate) fn seal_all(connection: &Connection) -> Result<(), StoreError> {
    let mut previous = String::new();
    for (id, decision, _) in rows(connection)? {
        previous = seal(&previous, id, &decision);
        connection.execute(
            "UPDATE audit SET seal = ?1 WHERE id = ?2",
            params![previous, id],
        )?;
    }
    Ok(())
}

impl Store {
    pub fn record_decision(&mut self, decision: &Decision) -> Result<(), StoreError> {
        let tx = self.write()?;
        let previous: String = tx
            .query_row("SELECT seal FROM audit ORDER BY id DESC LIMIT 1", [], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or_default();
        tx.execute(
            "INSERT INTO audit (actor, verb, target, resource, reference, allowed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                decision.actor,
                decision.verb,
                decision.target,
                decision.resource,
                decision.reference,
                decision.allowed
            ],
        )?;
        let id = tx.last_insert_rowid();
        let at: i64 = tx.query_row("SELECT at FROM audit WHERE id = ?1", [id], |r| r.get(0))?;
        let mut written = decision.clone();
        written.at = u64::try_from(at).unwrap_or_default();
        tx.execute(
            "UPDATE audit SET seal = ?1 WHERE id = ?2",
            params![seal(&previous, id, &written), id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Recompute every seal. `known` is a head noted earlier, if any.
    pub fn verify_trail(&self, known: Option<&str>) -> Result<Trail, StoreError> {
        let mut trail = Trail {
            entries: 0,
            head: String::new(),
            broken: None,
            holds: known.is_none(),
        };
        for (id, decision, written) in rows(&self.connection)? {
            if seal(&trail.head, id, &decision) != written {
                trail.broken = Some(id);
                break;
            }
            trail.holds |= known == Some(written.as_str());
            trail.head = written;
            trail.entries += 1;
        }
        Ok(trail)
    }

    /// The whole trail, oldest first, with the plan and outcome of each job.
    pub fn export_trail(&self) -> Result<Vec<Entry>, StoreError> {
        let mut entries = Vec::new();
        for (id, decision, seal) in rows(&self.connection)? {
            let job: Option<(Option<String>, String)> = self
                .connection
                .query_row(
                    "SELECT approved, state FROM jobs WHERE target = ?1
                         AND (idempotency_key = ?2 OR CAST(id AS TEXT) = ?2)
                     ORDER BY idempotency_key = ?2 DESC LIMIT 1",
                    params![decision.target, decision.reference],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let (plan, result) = job.map_or((None, None), |(p, s)| (p, Some(s)));
            entries.push(Entry {
                id,
                decision,
                seal,
                plan,
                result,
            });
        }
        Ok(entries)
    }
}
