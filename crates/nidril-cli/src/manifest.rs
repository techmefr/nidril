//! Declarations as files: checked strictly and compared. Nothing is applied.

use nidril_core::manifest::KINDS;
use serde::Deserialize;
use std::{collections::BTreeMap, error::Error, fs, path::Path};

const VERSION: u32 = 1;
/// A setting named like this holds a secret, so it may only be referred to.
const SECRET_HINTS: [&str; 4] = ["password", "secret", "token", "key"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Declaration {
    version: u32,
    kind: String,
    name: String,
    #[serde(default)]
    parameters: BTreeMap<String, String>,
    /// Variable to the name of a secret, never its value.
    #[serde(default)]
    secrets: BTreeMap<String, String>,
}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Messages name fields and places, never values: a value may be a secret.
pub fn load(path: &Path) -> Result<Declaration, Box<dyn Error>> {
    let declaration: Declaration = serde_json::from_slice(&fs::read(path)?).map_err(|e| {
        format!(
            "{}: not a declaration (line {}, column {})",
            path.display(),
            e.line(),
            e.column()
        )
    })?;
    if declaration.version != VERSION {
        return Err("unsupported version".into());
    }
    if !KINDS.contains(&declaration.kind.as_str()) {
        return Err("unknown kind".into());
    }
    if !is_name(&declaration.name) {
        return Err("name: a-z, 0-9 and -".into());
    }
    if let Some(field) = declaration.parameters.keys().find(|field| {
        let field = field.to_ascii_lowercase();
        SECRET_HINTS.iter().any(|hint| field.contains(hint))
    }) {
        return Err(format!("parameters.{field}: declare it under secrets").into());
    }
    if let Some((field, _)) = declaration.secrets.iter().find(|(_, name)| !is_name(name)) {
        return Err(format!("secrets.{field}: the name of a secret, not its value").into());
    }
    Ok(declaration)
}

fn changes(
    group: &str,
    old: &BTreeMap<String, String>,
    new: &BTreeMap<String, String>,
    out: &mut Vec<String>,
) {
    for (field, value) in new {
        match old.get(field) {
            None => out.push(format!("+ {group}.{field}")),
            Some(before) if before != value => out.push(format!("~ {group}.{field}")),
            Some(_) => {}
        }
    }
    let removed = old.keys().filter(|field| !new.contains_key(*field));
    out.extend(removed.map(|field| format!("- {group}.{field}")));
}

/// What applying `new` over `old` would touch.
pub fn diff(old: &Declaration, new: &Declaration) -> Result<Vec<String>, Box<dyn Error>> {
    if old.name != new.name || old.kind != new.kind {
        return Err("the two declarations are not of the same object".into());
    }
    let mut out = Vec::new();
    changes("parameters", &old.parameters, &new.parameters, &mut out);
    changes("secrets", &old.secrets, &new.secrets, &mut out);
    Ok(out)
}

pub fn summary(declaration: &Declaration) -> String {
    format!(
        "kind={}\nname={}\nparameters={}\nsecrets={}\nmode=read-only",
        declaration.kind,
        declaration.name,
        declaration.parameters.len(),
        declaration.secrets.len()
    )
}
