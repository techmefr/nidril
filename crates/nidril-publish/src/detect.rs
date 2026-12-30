//! The build command of a tree that declares none. Names are read, nothing runs.

/// Lock file to command. The lock makes the build repeatable.
const LOCKS: &[(&str, &str)] = &[
    ("package-lock.json", "npm ci && npm run build"),
    (
        "pnpm-lock.yaml",
        "pnpm install --frozen-lockfile && pnpm run build",
    ),
    (
        "yarn.lock",
        "yarn install --frozen-lockfile && yarn run build",
    ),
];

/// `files` are the names found in the directory that is built.
pub fn command(files: &[&str]) -> Result<Vec<String>, String> {
    if !files.contains(&"package.json") {
        return Err("no build command is declared and none is recognised".into());
    }
    let found: Vec<&(&str, &str)> = LOCKS
        .iter()
        .filter(|(lock, _)| files.contains(lock))
        .collect();
    match found[..] {
        [(_, line)] => Ok(["sh", "-c", line].map(String::from).to_vec()),
        [] => Err("package.json without a lock file: declare the build command".into()),
        _ => {
            let locks: Vec<&str> = found.iter().map(|(lock, _)| *lock).collect();
            Err(format!(
                "several lock files ({}): declare the build command",
                locks.join(", ")
            ))
        }
    }
}
