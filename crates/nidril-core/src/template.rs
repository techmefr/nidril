//! Catalogue templates: trusted, previewed, and exported without credentials.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Template {
    pub name: String,
    pub digest: String,
    pub parameters: Vec<String>,
    pub volumes: Vec<String>,
    pub network: Vec<String>,
    pub permissions: Vec<String>,
    pub memory_mb: u64,
    pub health: String,
    /// Parameters whose value is drawn where the service runs.
    pub secrets: BTreeSet<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    /// Unknown, or changed since it was signed off.
    Untrusted,
    Unknown(String),
    Missing(String),
}

/// What a person sees before anything is created.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Preview {
    pub volumes: Vec<String>,
    pub network: Vec<String>,
    pub permissions: Vec<String>,
    pub memory_mb: u64,
}

/// `trusted` maps a template name to the digest that was signed off.
pub fn preview(
    template: &Template,
    trusted: &BTreeMap<String, String>,
    given: &BTreeMap<String, String>,
) -> Result<Preview, Refused> {
    if trusted.get(&template.name) != Some(&template.digest) {
        return Err(Refused::Untrusted);
    }
    if let Some(extra) = given
        .keys()
        .find(|k| !template.parameters.contains(k) || template.secrets.contains(*k))
    {
        return Err(Refused::Unknown(extra.clone()));
    }
    if let Some(missing) = template
        .parameters
        .iter()
        .find(|p| !template.secrets.contains(*p) && given.get(*p).is_none_or(String::is_empty))
    {
        return Err(Refused::Missing(missing.clone()));
    }
    Ok(Preview {
        volumes: template.volumes.clone(),
        network: template.network.clone(),
        permissions: template.permissions.clone(),
        memory_mb: template.memory_mb,
    })
}

/// Only a workload that declared the service may reach it.
pub fn may_connect(service: &str, declared: &BTreeMap<String, Vec<String>>, from: &str) -> bool {
    declared
        .get(from)
        .is_some_and(|needs| needs.iter().any(|n| n == service))
}

/// What goes to a repository: secret parameters by name only.
pub fn export(template: &Template, values: &BTreeMap<String, String>) -> String {
    let mut lines = vec![format!("template={}@{}", template.name, template.digest)];
    for (name, value) in values {
        if template.secrets.contains(name) {
            lines.push(format!("{name}=<secret>"));
        } else {
            lines.push(format!("{name}={value}"));
        }
    }
    lines.join("\n")
}
