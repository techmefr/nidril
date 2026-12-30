//! A fresh checkout of an approved commit, built with a bare environment and a
//! time limit.

use crate::{config::Config, Outcome};
use nidril_core::Revision;
use rustix::process::{kill_process_group, Pid, Signal};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Wait at most `limit`, then kill the whole group. `None` means out of time.
fn bounded(command: &mut Command, limit: Duration) -> Outcome<Option<ExitStatus>> {
    // Its own group, so that nothing left hanging survives it.
    let mut child = command.process_group(0).spawn()?;
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if started.elapsed() >= limit {
            break None;
        }
        thread::sleep(Duration::from_millis(20));
    };
    if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(group, Signal::KILL);
    }
    let _ = child.wait();
    Ok(status)
}

fn git(config: &Config, tree: &Path, args: &[&str]) -> Outcome<()> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(tree)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let limit = Duration::from_secs(config.timeout_seconds);
    match bounded(&mut command, limit)? {
        Some(status) if status.success() => Ok(()),
        _ => Err(format!("git {} failed", args[0]).into()),
    }
}

fn tip(tree: &Path) -> Outcome<Revision> {
    let output = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(["rev-parse", "origin/approved"])
        .output()?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().parse()?)
}

/// Check out `commit`, or the tip of the branch, into `tree`. Refused: a commit
/// that is not on the approved branch, or one older than what is `live`.
pub fn checkout(
    config: &Config,
    tree: &Path,
    commit: Option<&Revision>,
    live: Option<&Revision>,
) -> Outcome<Revision> {
    if tree.exists() {
        fs::remove_dir_all(tree)?;
    }
    fs::create_dir_all(tree)?;
    git(config, tree, &["init", "--quiet"])?;
    let branch = format!("+refs/heads/{}:refs/remotes/origin/approved", config.branch);
    git(
        config,
        tree,
        &["fetch", "--quiet", "--", &config.source, &branch],
    )?;
    let commit = match commit {
        Some(commit) => commit.clone(),
        None => tip(tree)?,
    };
    let ancestor = |old: &str, new: &str| {
        git(config, tree, &["merge-base", "--is-ancestor", old, new]).is_ok()
    };
    if !ancestor(commit.as_str(), "origin/approved") {
        return Err("the commit is not on the approved branch".into());
    }
    if let Some(live) = live.filter(|live| **live != commit) {
        if ancestor(commit.as_str(), live.as_str()) {
            return Err("the commit is older than what is live".into());
        }
    }
    git(
        config,
        tree,
        &["checkout", "--quiet", "--detach", commit.as_str()],
    )?;
    Ok(commit)
}

/// Run the build; return the directory it produced.
pub fn run(
    config: &Config,
    secrets: &BTreeMap<String, String>,
    tree: &Path,
    log: &Path,
) -> Outcome<PathBuf> {
    let log = fs::File::create(log)?;
    let mut command = Command::new(&config.build[0]);
    command
        .args(&config.build[1..])
        .current_dir(tree)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", tree)
        .envs(&config.environment)
        .envs(secrets)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    match bounded(&mut command, Duration::from_secs(config.timeout_seconds))? {
        Some(status) if status.success() => Ok(tree.join(&config.output)),
        Some(_) => Err("the build failed".into()),
        None => Err("the build ran out of time".into()),
    }
}
