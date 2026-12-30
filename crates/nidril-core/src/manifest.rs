//! A declared state is applied to the revision it was written against.

use std::collections::BTreeMap;

pub const KINDS: [&str; 2] = ["service", "job"];

#[derive(Clone, Debug)]
pub struct Manifest {
    pub kind: String,
    pub name: String,
    pub based_on: u64,
    pub spec: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    UnknownKind,
    Conflict { current: u64 },
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct State {
    objects: BTreeMap<String, (u64, String)>,
}

impl State {
    pub fn revision(&self, name: &str) -> u64 {
        self.objects.get(name).map_or(0, |(revision, _)| *revision)
    }

    /// Whether applying would change something. It cannot change anything.
    pub fn plan(&self, manifest: &Manifest) -> Result<bool, Refused> {
        if !KINDS.contains(&manifest.kind.as_str()) {
            return Err(Refused::UnknownKind);
        }
        let current = self.revision(&manifest.name);
        if manifest.based_on != current {
            return Err(Refused::Conflict { current });
        }
        Ok(self
            .objects
            .get(&manifest.name)
            .is_none_or(|(_, spec)| *spec != manifest.spec))
    }

    pub fn apply(&mut self, manifest: &Manifest) -> Result<u64, Refused> {
        if self.plan(manifest)? {
            let next = manifest.based_on + 1;
            self.objects
                .insert(manifest.name.clone(), (next, manifest.spec.clone()));
        }
        Ok(self.revision(&manifest.name))
    }
}
