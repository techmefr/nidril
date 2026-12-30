//! Projects and environments. Everything points at identifiers, never at names.

use crate::access::{decide, Object, Rule, Verb};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Project {
    pub id: u64,
    pub organisation: String,
    pub name: String,
    pub jobs: Vec<u64>,
    pub secret_refs: Vec<u64>,
}

impl Project {
    pub fn rename(&mut self, name: &str) {
        self.name = name.into();
    }
}

/// Only what the caller may read is found. Rules name projects by identifier.
pub fn search<'a>(
    projects: &'a [Project],
    text: &str,
    rules: &[Rule],
    principal: &str,
    now: u64,
) -> Vec<&'a Project> {
    projects
        .iter()
        .filter(|p| p.name.contains(text))
        .filter(|p| {
            let object = Object {
                organisation: p.organisation.clone(),
                project: p.id.to_string(),
                environment: String::new(),
                host: String::new(),
                resource: String::new(),
            };
            decide(rules, principal, Verb::Read, &object, now)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    Production,
    Staging,
    Preview,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SecretRef {
    pub name: String,
    /// The stage whose secret it is.
    pub of: Stage,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Service {
    pub id: u64,
    pub name: String,
    pub secrets: Vec<SecretRef>,
    pub volumes: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Environment {
    pub id: u64,
    pub stage: Stage,
    pub services: Vec<Service>,
    pub quota: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    Quota,
    ProductionNeedsApprover,
}

impl Environment {
    /// Copy the configuration under new identifiers. No data follows, and no
    /// reference to a production secret.
    pub fn clone_as(&self, stage: Stage, next_id: &mut u64) -> Self {
        let mut fresh = || {
            *next_id += 1;
            *next_id
        };
        Self {
            id: fresh(),
            stage,
            quota: self.quota,
            services: self
                .services
                .iter()
                .map(|service| Service {
                    id: fresh(),
                    name: service.name.clone(),
                    secrets: service
                        .secrets
                        .iter()
                        .filter(|s| s.of != Stage::Production)
                        .cloned()
                        .collect(),
                    volumes: Vec::new(),
                })
                .collect(),
        }
    }

    /// Add a service, or change nothing at all.
    pub fn add(
        &mut self,
        service: Service,
        rules: &[Rule],
        principal: &str,
        object: &Object,
        now: u64,
    ) -> Result<(), Refused> {
        if self.stage == Stage::Production
            && !decide(rules, principal, Verb::Approve, object, now)
        {
            return Err(Refused::ProductionNeedsApprover);
        }
        if self.services.len() >= self.quota {
            return Err(Refused::Quota);
        }
        self.services.push(service);
        Ok(())
    }
}
