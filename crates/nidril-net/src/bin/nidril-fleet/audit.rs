//! Checking and exporting the audit trail, on the controller's own host.

use crate::Outcome;
use nidril_store::Store;
use serde_json::json;
use std::path::Path;

fn open(dir: &Path) -> Result<Store, Box<dyn std::error::Error>> {
    let path = dir.join("state.db");
    if !path.is_file() {
        return Err("no controller database here".into());
    }
    Ok(Store::open(&path)?)
}

pub fn verify(dir: &Path, known: Option<&str>) -> Outcome {
    let trail = open(dir)?.verify_trail(known)?;
    println!("entries={} head={}", trail.entries, trail.head);
    if let Some(id) = trail.broken {
        return Err(format!("the trail was altered at entry {id}").into());
    }
    if !trail.holds {
        return Err("the head noted earlier is gone: entries were removed".into());
    }
    Ok(())
}

/// One JSON object per line.
pub fn export(dir: &Path) -> Outcome {
    for entry in open(dir)?.export_trail()? {
        let d = &entry.decision;
        println!(
            "{}",
            json!({
                "id": entry.id,
                "at": d.at,
                "actor": d.actor,
                "action": d.verb,
                "target": d.target,
                "resource": d.resource,
                "reference": d.reference,
                "allowed": d.allowed,
                "plan": entry.plan,
                "result": entry.result,
                "seal": entry.seal,
            })
        );
    }
    Ok(())
}
