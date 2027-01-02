//! The build command of a tree that declares none. Names are read, nothing runs.

use crate::progress::{BUILDS, INSTALLS};

/// Lock file to what installs and what runs a script. The lock makes the build
/// repeatable.
const LOCKS: &[(&str, &str, &str)] = &[
    ("package-lock.json", "npm ci", "npm run"),
    (
        "pnpm-lock.yaml",
        "pnpm install --frozen-lockfile",
        "pnpm run",
    ),
    ("yarn.lock", "yarn install --frozen-lockfile", "yarn run"),
];
pub(crate) const USUAL: &str = "build";

pub(crate) fn is_locked(files: &[&str]) -> bool {
    LOCKS.iter().any(|(lock, ..)| files.contains(lock))
}

/// Pages written by hand: there is nothing to build, and the directory is the site.
pub fn is_plain(files: &[&str]) -> bool {
    files.contains(&"index.html") && !files.contains(&"package.json")
}

/// `files` are the names found in the directory that is built.
pub fn command(files: &[&str]) -> Result<Vec<String>, String> {
    command_from(files, USUAL, None)
}

/// The same with another script, or a lock file further up: `above` leads there.
pub(crate) fn command_from(
    files: &[&str],
    script: &str,
    above: Option<&str>,
) -> Result<Vec<String>, String> {
    if !files.contains(&"package.json") {
        return Err("no build command is declared and none is recognised".into());
    }
    let found: Vec<&(&str, &str, &str)> = LOCKS
        .iter()
        .filter(|(lock, ..)| files.contains(lock))
        .collect();
    match found[..] {
        [(_, install, run)] => {
            let install = match above {
                Some(path) => format!("(cd {path} && {install})"),
                None => (*install).into(),
            };
            let line =
                format!("echo '{INSTALLS}' && {install} && echo '{BUILDS}' && {run} {script}");
            Ok(["sh".into(), "-c".into(), line].to_vec())
        }
        [] => Err("package.json without a lock file: declare the build command".into()),
        _ => {
            let locks: Vec<&str> = found.iter().map(|(lock, ..)| *lock).collect();
            Err(format!(
                "several lock files ({}): declare the build command",
                locks.join(", ")
            ))
        }
    }
}
