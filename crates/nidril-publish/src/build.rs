//! A fresh checkout of an approved commit, built with a bare environment and a
//! time limit.

use crate::{
    config::{Config, Secrets},
    detect, Outcome,
};
use nidril_core::Revision;
use rustix::process::{kill_process_group, Pid, Signal};
use std::{
    ffi::OsString,
    fmt, fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

/// How often a build is asked whether it must go on.
const ASKED: Duration = Duration::from_millis(500);

/// Where the pages of a site that is not built are put together.
const GATHERED: &str = ".nidril-pages";

/// Someone asked for the build to stop.
#[derive(Debug)]
pub(crate) struct Halted;

impl fmt::Display for Halted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the build was stopped on request")
    }
}

impl std::error::Error for Halted {}

/// Wait at most `limit`, then kill the whole group. `None` means out of time.
pub(crate) fn bounded(command: &mut Command, limit: Duration) -> Outcome<Option<ExitStatus>> {
    watched(command, limit, &|| false)
}

/// The same, which also ends with `Halted` as soon as `is_halted`.
fn watched(
    command: &mut Command,
    limit: Duration,
    is_halted: &dyn Fn() -> bool,
) -> Outcome<Option<ExitStatus>> {
    // Its own group, so that nothing left hanging survives it.
    let mut child = command.process_group(0).spawn()?;
    let started = Instant::now();
    let mut asked = Instant::now();
    let mut halted = false;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if started.elapsed() >= limit {
            break None;
        }
        if asked.elapsed() >= ASKED {
            asked = Instant::now();
            halted = is_halted();
            if halted {
                break None;
            }
        }
        thread::sleep(Duration::from_millis(20));
    };
    if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(group, Signal::KILL);
    }
    let _ = child.wait();
    if halted {
        return Err(Halted.into());
    }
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
    if let Some(reader) = &config.reader {
        command
            .env_remove("GIT_SSH_COMMAND")
            .env("GIT_SSH", reader)
            .env("GIT_SSH_VARIANT", "ssh");
    }
    let limit = Duration::from_secs(config.timeout_seconds);
    match bounded(&mut command, limit)? {
        Some(status) if status.success() => Ok(()),
        _ if config.reader.is_some() && args[0] == "fetch" => {
            Err("the repository was not read: look at its key, its forge and its branch".into())
        }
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
    // Their content comes from somewhere nobody approved.
    if fs::symlink_metadata(tree.join(".gitmodules")).is_ok() {
        return Err("submodules are not allowed".into());
    }
    Ok(commit)
}

/// Whether `live`, on the approved branch, already holds `commit` and more.
pub fn is_behind(
    config: &Config,
    tree: &Path,
    commit: &Revision,
    live: &Revision,
) -> Outcome<bool> {
    if live == commit {
        return Ok(false);
    }
    checkout(config, tree, None, None)?;
    let asked = [
        "merge-base",
        "--is-ancestor",
        commit.as_str(),
        live.as_str(),
    ];
    Ok(git(config, tree, &asked).is_ok())
}

/// Whether something watched changed between the two commits. When git cannot
/// tell, it did.
pub fn touched(config: &Config, tree: &Path, live: &Revision, commit: &Revision) -> bool {
    if config.paths.is_empty() {
        return true;
    }
    let mut args = vec!["--literal-pathspecs", "diff", "--quiet"];
    args.extend([live.as_str(), commit.as_str(), "--"]);
    args.extend(config.paths.iter().filter_map(|path| path.to_str()));
    git(config, tree, &args).is_err()
}

/// `path` with its links followed, which must not leave the tree.
fn within(tree: &Path, path: &Path) -> Outcome<PathBuf> {
    let real = fs::canonicalize(path)?;
    if !real.starts_with(fs::canonicalize(tree)?) {
        return Err("the path leaves the checkout".into());
    }
    Ok(real)
}

fn names(directory: &Path) -> Outcome<Vec<String>> {
    Ok(fs::read_dir(directory)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<std::io::Result<Vec<_>>>()?)
}

/// What builds `directory`. In a repository of several packages, the lock file is
/// often that of all of them, further up.
fn found(tree: &Path, directory: &Path, script: Option<&str>) -> Outcome<Vec<String>> {
    let tree = fs::canonicalize(tree)?;
    let mut files = names(directory)?;
    let mut above = String::new();
    let parents = directory.ancestors().skip(1);
    for parent in parents.take_while(|parent| parent.starts_with(&tree)) {
        if detect::is_locked(&files.iter().map(String::as_str).collect::<Vec<_>>()) {
            break;
        }
        above += "../";
        let more = names(parent)?;
        files.extend(more.into_iter().filter(|name| detect::is_locked(&[name])));
    }
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let above = (!above.is_empty()).then_some(above.as_str());
    let script = script.unwrap_or(detect::USUAL);
    Ok(detect::command_from(&files, script, above)?)
}

/// The pages of `directory` by themselves: what is hidden, the history first, is
/// not one of them.
fn gathered(directory: &Path) -> Outcome<PathBuf> {
    let files = names(directory)?;
    let output = directory.join(GATHERED);
    fs::create_dir(&output)?;
    for name in files.iter().filter(|name| !name.starts_with('.')) {
        fs::rename(directory.join(name), output.join(name))?;
    }
    uncover(&output)?;
    Ok(output)
}

/// A hidden file is no more a page further down.
fn uncover(directory: &Path) -> Outcome<()> {
    for entry in fs::read_dir(directory)? {
        let (entry, is_hidden) = entry.map(|one| {
            let is_hidden = one.file_name().to_string_lossy().starts_with('.');
            (one, is_hidden)
        })?;
        match (entry.file_type()?.is_dir(), is_hidden) {
            (true, true) => fs::remove_dir_all(entry.path())?,
            (false, true) => fs::remove_file(entry.path())?,
            (true, false) => uncover(&entry.path())?,
            (false, false) => {}
        }
    }
    Ok(())
}

/// Run the build; return the directory it produced.
pub fn run(
    config: &Config,
    secrets: &Secrets,
    tree: &Path,
    log: &Path,
    is_halted: &dyn Fn() -> bool,
) -> Outcome<PathBuf> {
    let log = fs::File::create(log)?;
    let directory = within(tree, &tree.join(&config.directory))?;
    let files = names(&directory)?;
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let is_asked = !config.build.is_empty() || config.script.is_some();
    if !is_asked && detect::is_plain(&files) {
        return gathered(&directory);
    }
    let build = if config.build.is_empty() {
        found(tree, &directory, config.script.as_deref())?
    } else {
        config.build.clone()
    };
    let mut words: Vec<OsString> = config.isolate.iter().map(OsString::from).collect();
    if !words.is_empty() {
        words.push(fs::canonicalize(tree)?.into());
    }
    words.extend(build.iter().map(OsString::from));
    let mut command = Command::new(&words[0]);
    command
        .args(&words[1..])
        .current_dir(&directory)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", tree)
        .envs(&config.environment)
        .envs(&secrets.public)
        .envs(&secrets.build)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    let limit = Duration::from_secs(config.timeout_seconds);
    match watched(&mut command, limit, is_halted)? {
        Some(status) if status.success() => within(tree, &directory.join(&config.output)),
        Some(_) => Err("the build failed".into()),
        None => Err("the build ran out of time".into()),
    }
}
