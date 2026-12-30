//! A fresh checkout of an approved commit, built with a bare environment and a
//! time limit.

use crate::{config::Config, Outcome};
use nidril_core::Revision;
use rustix::process::{kill_process_group, Pid, Signal};
use std::{
    fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn git(tree: &Path, args: &[&str]) -> Outcome<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(format!("git {} failed", args[0]).into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Check out `commit`, or the tip of the branch, into `tree`. A commit that is
/// not on the approved branch is refused.
pub fn checkout(config: &Config, tree: &Path, commit: Option<&Revision>) -> Outcome<Revision> {
    if tree.exists() {
        fs::remove_dir_all(tree)?;
    }
    fs::create_dir_all(tree)?;
    git(tree, &["init", "--quiet"])?;
    let branch = format!("+refs/heads/{}:refs/remotes/origin/approved", config.branch);
    git(tree, &["fetch", "--quiet", "--", &config.source, &branch])?;
    let commit: Revision = match commit {
        Some(commit) => commit.clone(),
        None => git(tree, &["rev-parse", "origin/approved"])?.parse()?,
    };
    git(
        tree,
        &[
            "merge-base",
            "--is-ancestor",
            commit.as_str(),
            "origin/approved",
        ],
    )
    .map_err(|_| "the commit is not on the approved branch")?;
    git(tree, &["checkout", "--quiet", "--detach", commit.as_str()])?;
    Ok(commit)
}

/// Run the build; return the directory it produced.
pub fn run(config: &Config, tree: &Path, log: &Path) -> Outcome<PathBuf> {
    let log = fs::File::create(log)?;
    let mut child = Command::new(&config.build[0])
        .args(&config.build[1..])
        .current_dir(tree)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", tree)
        .envs(&config.environment)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        // Its own group, so that a build left hanging dies with its children.
        .process_group(0)
        .spawn()?;
    let limit = Duration::from_secs(config.timeout_seconds);
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if started.elapsed() >= limit {
            break None;
        }
        thread::sleep(Duration::from_millis(50));
    };
    if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
        // Also reaps whatever the build left running behind it.
        let _ = kill_process_group(group, Signal::KILL);
    }
    let _ = child.wait();
    match status {
        Some(status) if status.success() => Ok(tree.join(&config.output)),
        Some(_) => Err("the build failed".into()),
        None => Err("the build ran out of time".into()),
    }
}
