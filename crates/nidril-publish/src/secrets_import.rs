//! Several build secrets at once, from a `.env` text: shown masked first,
//! written only when the operator says so, and all or none.

use crate::{config::Config, Outcome};
use nidril_core::environment_file::import;
use std::{collections::BTreeMap, fs, io::Write, os::unix::fs::OpenOptionsExt, path::Path};

/// Only the variables the configuration already hands to the build may be set.
/// Returns what was, or would be, done; values are never part of it.
pub fn import_secrets(config: &Config, dir: &Path, text: &str, apply: bool) -> Outcome<String> {
    let mut read = BTreeMap::new();
    import(&mut read, text).map_err(|line| format!("line {line} cannot be read"))?;
    let mut planned = Vec::new();
    for (name, value) in &read {
        let file = config
            .secret_environment
            .get(name)
            .ok_or_else(|| format!("{name} is not a secret of this build"))?;
        if file.contains(['/', '\\']) || file.starts_with('.') {
            return Err(format!("{name}: its file name is not plain").into());
        }
        if value.trim().len() < 16 {
            return Err(format!("{name}: at least 16 characters").into());
        }
        planned.push((name, file, value.trim()));
    }
    let mut told = String::new();
    for (name, file, _) in &planned {
        let change = if dir.join(file).exists() {
            "replaced"
        } else {
            "new"
        };
        told.push_str(&format!("{name}=******** {change}\n"));
    }
    if !apply {
        return Ok(told + "nothing written; add --apply\n");
    }
    // Every file is ready before the first one takes its place.
    for (_, file, value) in &planned {
        let waiting = dir.join(format!(".{file}.new"));
        let _ = fs::remove_file(&waiting);
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&waiting)?
            .write_all(value.as_bytes())?;
    }
    for (_, file, _) in &planned {
        fs::rename(dir.join(format!(".{file}.new")), dir.join(file))?;
    }
    Ok(told + "written; restart the publisher to use them\n")
}
