//! Checking, saving and restoring the controller's directory, on its own host
//! and without the network.

use crate::{
    files::{create_private, replace},
    Outcome,
};
use nidril_store::{Store, SCHEMA_VERSION};
use std::{
    fs, io,
    net::{TcpStream, ToSocketAddrs},
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DATABASE: &str = "state.db";
/// Files that must stay readable by the controller alone.
const SECRET: [&str; 2] = ["ca.key", "controller.key"];
const PUBLIC: [&str; 3] = ["ca.crt", "ca.from", "controller.crt"];
const AUTHORITY_DAYS: u64 = 825;
const LEAF_DAYS: u64 = 90;
/// Longer than a long poll and its retry.
const ONLINE_SECONDS: u64 = 90;
const DAY: u64 = 86_400;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

struct Report {
    problems: usize,
}

impl Report {
    fn line(&mut self, sound: bool, name: &str, detail: &str) {
        let mark = if sound { "ok" } else { "problem" };
        self.problems += usize::from(!sound);
        println!("{mark} {name}: {detail}");
    }
}

/// Days left before `end`, and whether that is comfortable.
fn remaining(report: &mut Report, name: &str, end: u64) {
    let days = end.saturating_sub(now()) / DAY;
    report.line(days > 7, name, &format!("{days} days left"));
}

fn files(report: &mut Report, dir: &Path) {
    for name in SECRET {
        match fs::metadata(dir.join(name)) {
            Ok(found) if found.permissions().mode() & 0o077 == 0 => {
                report.line(true, name, "present, owner only");
            }
            Ok(_) => report.line(false, name, "readable by others"),
            Err(_) => report.line(false, name, "missing"),
        }
    }
    for name in PUBLIC {
        let present = dir.join(name).is_file();
        report.line(present, name, if present { "present" } else { "missing" });
    }
    let from = fs::read_to_string(dir.join("ca.from"))
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok());
    if let Some(from) = from {
        remaining(report, "authority", from + AUTHORITY_DAYS * DAY);
    }
    let written = fs::metadata(dir.join("controller.crt"))
        .and_then(|found| found.modified())
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    if let Some(written) = written {
        remaining(report, "certificate", written.as_secs() + LEAF_DAYS * DAY);
    }
}

/// Whether the database can be used by this release. Changes nothing.
fn database(report: &mut Report, path: &Path) -> bool {
    if !path.is_file() {
        report.line(false, "database", "missing");
        return false;
    }
    match Store::inspect(path) {
        Ok(found) if found.schema > SCHEMA_VERSION => {
            report.line(false, "database", "written by a newer release");
            false
        }
        Ok(found) if found.sound => {
            report.line(true, "database", &format!("sound, schema {}", found.schema));
            true
        }
        _ => {
            report.line(false, "database", "damaged or unreadable");
            false
        }
    }
}

/// Print what is wrong, never a secret. An error if anything is.
pub fn doctor(dir: &Path, address: Option<&str>) -> Outcome {
    let mut report = Report { problems: 0 };
    report.line(true, "version", env!("CARGO_PKG_VERSION"));
    files(&mut report, dir);
    let path = dir.join(DATABASE);
    if database(&mut report, &path) && Store::inspect(&path)?.schema == SCHEMA_VERSION {
        for seen in Store::open(&path)?.heartbeats()? {
            let silent = now().saturating_sub(seen.seen_at);
            let state = if silent <= ONLINE_SECONDS {
                "online".to_string()
            } else {
                format!("silent for {silent} s")
            };
            report.line(
                silent <= ONLINE_SECONDS,
                &format!("agent {}", seen.agent),
                &state,
            );
        }
        for agent in Store::open(&path)?.never_seen()? {
            report.line(false, &format!("agent {agent}"), "never called");
        }
    }
    if let Some(address) = address {
        let reached = address
            .to_socket_addrs()
            .ok()
            .and_then(|mut found| found.next())
            .is_some_and(|a| TcpStream::connect_timeout(&a, Duration::from_secs(5)).is_ok());
        let detail = if reached { "answers" } else { "unreachable" };
        report.line(reached, "controller", detail);
    }
    match report.problems {
        0 => Ok(()),
        count => Err(format!("{count} problem(s)").into()),
    }
}

/// The controller's database, never created by looking for it.
fn existing(dir: &Path) -> Result<Store, Box<dyn std::error::Error>> {
    let path = dir.join(DATABASE);
    if !path.is_file() {
        return Err(format!("no controller in {}", dir.display()).into());
    }
    Ok(Store::open(&path)?)
}

fn private_dir(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new().mode(0o700).create(path)
}

/// A consistent copy, taken while the controller runs. It holds the
/// authority's key: keep it where only you can read it.
pub fn backup(dir: &Path, out: &Path) -> Outcome {
    let store = existing(dir)?;
    private_dir(out)?;
    let copy = out.join(DATABASE);
    store.snapshot(&copy)?;
    fs::set_permissions(&copy, fs::Permissions::from_mode(0o600))?;
    for name in SECRET {
        create_private(&out.join(name), &fs::read(dir.join(name))?)?;
    }
    for name in PUBLIC {
        replace(&out.join(name), &fs::read(dir.join(name))?)?;
    }
    Ok(())
}

/// Put a backup back into an empty directory. Stop the controller first.
pub fn restore(from: &Path, dir: &Path) -> Outcome {
    let database = from.join(DATABASE);
    let found = Store::inspect(&database)?;
    if !found.sound || found.schema > SCHEMA_VERSION {
        return Err("the backup is damaged or newer than this release".into());
    }
    if fs::read_dir(dir)?.next().is_some() {
        return Err("the directory is not empty: nothing is overwritten".into());
    }
    for name in SECRET {
        create_private(&dir.join(name), &fs::read(from.join(name))?)?;
    }
    for name in PUBLIC {
        replace(&dir.join(name), &fs::read(from.join(name))?)?;
    }
    create_private(&dir.join(DATABASE), &fs::read(database)?)?;
    let dropped = Store::open(&dir.join(DATABASE))?.settle_restored()?;
    println!("restored; {dropped} unfinished job(s) will not be run");
    println!("apply again the revocations and rule changes made since the backup");
    Ok(())
}

/// The settings as readable JSON, without any key or certificate.
pub fn export(dir: &Path) -> Outcome {
    let store = existing(dir)?;
    let places: Vec<_> = store
        .places()?
        .into_iter()
        .map(|(agent, p)| {
            serde_json::json!({
                "agent": agent,
                "organisation": p.organisation,
                "project": p.project,
                "environment": p.environment,
            })
        })
        .collect();
    let rules: Vec<_> = store
        .rules()?
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "principal": r.principal,
                "effect": format!("{:?}", r.effect).to_lowercase(),
                "verb": format!("{:?}", r.verb).to_lowercase(),
                "organisation": r.scope.organisation,
                "project": r.scope.project,
                "environment": r.scope.environment,
                "host": r.scope.host,
                "resource": r.scope.resource,
                "not_before": r.not_before,
                "expires_at": r.expires_at,
            })
        })
        .collect();
    let members: Vec<_> = store
        .members()?
        .into_iter()
        .map(|m| {
            serde_json::json!({
                "organisation": m.organisation,
                "team": m.team,
                "principal": m.principal,
            })
        })
        .collect();
    let operators: Vec<_> = store
        .operators()?
        .into_iter()
        .map(|(principal, expires_at)| {
            serde_json::json!({ "principal": principal, "expires_at": expires_at })
        })
        .collect();
    let settings = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "schema": SCHEMA_VERSION,
        "places": places,
        "rules": rules,
        "members": members,
        "operators": operators,
    });
    println!("{}", serde_json::to_string_pretty(&settings)?);
    Ok(())
}
