//! A Git source: what may be fetched, and a credential that is never shown.

use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Adapter {
    GitHub,
    GitLab,
    Gitea,
    Forgejo,
    PlainGit,
}

/// Printing it, in any way, says only that there is one.
#[derive(Clone)]
pub struct Credential(String);

impl Credential {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// For the fetch itself only.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Credential(hidden)")
    }
}

#[derive(Clone, Debug)]
pub struct Source {
    pub adapter: Adapter,
    /// `owner/name`
    pub repository: String,
    pub credential: Option<Credential>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutOfScope;

/// `scope` lists what a project may use: `owner/name` or `owner/*`.
pub fn admit(source: &Source, scope: &[&str]) -> Result<(), OutOfScope> {
    let repository = source.repository.as_str();
    let (owner, name) = repository.split_once('/').ok_or(OutOfScope)?;
    let plain = |part: &str| !part.is_empty() && part != "." && part != "..";
    if !plain(owner) || !plain(name) || name.contains('/') {
        return Err(OutOfScope);
    }
    let allowed = scope
        .iter()
        .any(|entry| *entry == repository || entry.strip_suffix("/*").is_some_and(|o| o == owner));
    if allowed {
        Ok(())
    } else {
        Err(OutOfScope)
    }
}
