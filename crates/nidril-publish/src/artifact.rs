//! What is about to be published: its digest, and no secret inside.

use crate::{digest, hex, Outcome};
use aws_lc_rs::digest::{Context, SHA256};
use std::{fs, path::Path};

/// The digest of every file and its name, in a stable order. Fails if a secret
/// appears in any of them.
pub fn seal(directory: &Path, excluded: &[String], secrets: &[&[u8]]) -> Outcome<String> {
    let mut files = Vec::new();
    list(directory, directory, &mut files)?;
    // The digest describes what is published, no more.
    files.retain(|name| {
        let top = name.split_once('/').map(|(top, _)| top);
        !excluded.iter().any(|e| top == Some(e.as_str()))
    });
    files.sort();
    let mut context = Context::new(&SHA256);
    for name in files {
        let content = fs::read(directory.join(&name))?;
        let leaked = secrets
            .iter()
            .any(|s| content.windows(s.len()).any(|window| window == *s));
        if leaked {
            return Err("a secret is in the artifact".into());
        }
        context.update(format!("{name}\n{}\n", digest(&content)).as_bytes());
    }
    Ok(hex(context.finish().as_ref()))
}

fn list(base: &Path, directory: &Path, files: &mut Vec<String>) -> Outcome<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            list(base, &entry.path(), files)?;
        } else if kind.is_file() {
            let name = entry.path();
            let name = name.strip_prefix(base)?;
            files.push(name.to_str().ok_or("a file name is not text")?.to_string());
        } else {
            return Err("only files and directories can be published".into());
        }
    }
    Ok(())
}
