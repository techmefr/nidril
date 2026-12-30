//! What a past run used, so it can be run again the same, and what of its
//! output a reader may see.

use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Run {
    pub script: String,
    pub version: u32,
    pub parameters: BTreeMap<String, String>,
}

/// The definition of that version, even if newer ones exist.
pub fn replay<'a>(run: &Run, definitions: &'a BTreeMap<(String, u32), String>) -> Option<&'a str> {
    definitions
        .get(&(run.script.clone(), run.version))
        .map(String::as_str)
}

pub fn shown(output: &str, secrets: &[&str], may_read_secrets: bool) -> String {
    if may_read_secrets {
        return output.into();
    }
    secrets
        .iter()
        .filter(|s| !s.is_empty())
        .fold(output.to_string(), |text, secret| {
            text.replace(secret, "********")
        })
}
