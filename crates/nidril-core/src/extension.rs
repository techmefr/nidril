//! What an extension or an adapter may get, decided before it runs.

use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct Manifest {
    pub name: String,
    /// The interface version it was written for.
    pub api: u32,
    pub permissions: BTreeSet<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    Unknown,
    Incompatible(u32),
    TooMuch(Vec<String>),
}

/// An unknown one gets nothing, and nothing is changed when one is refused.
pub fn admit(
    manifest: &Manifest,
    known: &[&str],
    api: u32,
    grantable: &[&str],
) -> Result<(), Refused> {
    if !known.contains(&manifest.name.as_str()) {
        return Err(Refused::Unknown);
    }
    if manifest.api != api {
        return Err(Refused::Incompatible(manifest.api));
    }
    let excess: Vec<String> = manifest
        .permissions
        .iter()
        .filter(|p| !grantable.contains(&p.as_str()))
        .cloned()
        .collect();
    if excess.is_empty() {
        Ok(())
    } else {
        Err(Refused::TooMuch(excess))
    }
}
