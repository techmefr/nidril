//! Moving in and out: nothing secret goes along, nothing is silently dropped.

use std::collections::BTreeMap;

const SUPPORTED: &[&str] = &["name", "image", "port", "volume", "environment"];
const SECRET_HINTS: &[&str] = &["password", "secret", "token", "key"];

fn secret(field: &str) -> bool {
    let field = field.to_ascii_lowercase();
    SECRET_HINTS.iter().any(|hint| field.contains(hint))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Export {
    pub fields: BTreeMap<String, String>,
    pub unknown: Vec<String>,
}

pub fn export(service: &BTreeMap<String, String>) -> Export {
    let mut out = Export {
        fields: BTreeMap::new(),
        unknown: Vec::new(),
    };
    for (field, value) in service {
        if secret(field) {
            continue;
        }
        if SUPPORTED.contains(&field.as_str()) {
            out.fields.insert(field.clone(), value.clone());
        } else {
            out.unknown.push(field.clone());
        }
    }
    out
}

/// A compose service read into a plan. It takes text only: nothing is contacted.
pub fn compose_plan(keys: &[&str]) -> (Vec<String>, Vec<String>) {
    let supported = ["image", "ports", "volumes", "environment", "depends_on"];
    keys.iter()
        .map(|k| k.to_string())
        .partition(|k| supported.contains(&k.as_str()))
}

/// A support bundle: names of settings, never values that look secret.
pub fn bundle(settings: &BTreeMap<String, String>) -> Vec<String> {
    settings
        .iter()
        .map(|(k, v)| {
            if secret(k) {
                format!("{k}=[hidden]")
            } else {
                format!("{k}={v}")
            }
        })
        .collect()
}

/// Data stays unless a plan says to remove it.
pub fn removes_data(plan_removes_data: Option<bool>) -> bool {
    plan_removes_data == Some(true)
}
