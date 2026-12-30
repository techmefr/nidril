//! What is checked before an artefact is stored, and what stays of it after.

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Kind {
    File,
    Directory,
    /// Where the link points, as written.
    Link(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub path: String,
    pub kind: Kind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    Traversal(String),
    Link(String),
    TooLarge,
    Mutated,
}

/// How deep `path` ends up from where it starts, or `None` if it gets out.
fn depth(start: usize, path: &str) -> Option<usize> {
    if path.starts_with('/') || path.contains('\\') || path.contains('\0') {
        return None;
    }
    path.split('/').try_fold(start, |depth, part| match part {
        "" | "." => Some(depth),
        ".." => depth.checked_sub(1),
        _ => Some(depth + 1),
    })
}

/// An artefact that passed. Nothing in it can be changed afterwards.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stored {
    entries: Vec<Entry>,
    digest: String,
}

impl Stored {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn digest(&self) -> &str {
        &self.digest
    }
}

pub fn admit(
    entries: Vec<Entry>,
    size: u64,
    limit: u64,
    announced: &str,
    measured: &str,
) -> Result<Stored, Refused> {
    if size > limit {
        return Err(Refused::TooLarge);
    }
    if announced.is_empty() || announced != measured {
        return Err(Refused::Mutated);
    }
    for entry in &entries {
        let at = depth(0, &entry.path)
            .filter(|at| *at > 0 && !entry.path.split('/').any(|p| p == ".."))
            .ok_or_else(|| Refused::Traversal(entry.path.clone()))?;
        if let Kind::Link(target) = &entry.kind {
            depth(at - 1, target).ok_or_else(|| Refused::Link(entry.path.clone()))?;
        }
    }
    Ok(Stored {
        entries,
        digest: measured.into(),
    })
}
