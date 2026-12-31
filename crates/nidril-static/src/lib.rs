//! Linux static artifact publisher. The deployment root belongs to one trusted
//! Unix user; the build artifact must come from an isolated trusted producer.
//! No root operations, no shell, no network, no remote access.
#![cfg(unix)]

use nidril_core::Revision;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{symlink, OpenOptionsExt, PermissionsExt},
    },
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_FILES: u64 = 100_000;
const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_DEPTH: usize = 64;
type Result<T> = io::Result<T>;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    pub files: u64,
    pub bytes: u64,
}

/// What an artifact adapter leaves out of a release. The default publishes
/// everything that passes validation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    excluded: Vec<String>,
    application: bool,
}

impl Policy {
    /// For the release of a program that is run, not served as files: hidden
    /// names are kept, so are relative links that stay inside the artifact, and
    /// so is the right to execute.
    pub fn application(mut self) -> Self {
        self.application = true;
        self
    }

    /// Exclude the named directories found at the artifact root. Each name must
    /// be a single visible path component.
    pub fn excluding<I>(names: I) -> Result<Self>
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        let excluded: Vec<String> = names.into_iter().map(Into::into).collect();
        for name in &excluded {
            if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', '\0']) {
                return Err(invalid(format!(
                    "invalid excluded directory name: {name:?}"
                )));
            }
        }
        Ok(Self {
            excluded,
            application: false,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Status {
    pub current: Option<Revision>,
    pub previous: Option<Revision>,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
fn exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
fn real_dir(path: &Path) -> Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(invalid(format!("not a real directory: {}", path.display())));
    }
    Ok(())
}
fn check_index(path: &Path) -> Result<()> {
    let m = fs::symlink_metadata(path.join("index.html"))?;
    if !m.is_file() || m.len() == 0 {
        return Err(invalid("release requires a nonempty regular index.html"));
    }
    Ok(())
}

/// A link an application may carry: relative, never climbing above the artifact
/// even on the way, and leading to something inside it.
fn inner_link(root: &Path, link: &Path) -> Result<PathBuf> {
    let target = fs::read_link(link)?;
    let refused = || invalid(format!("link leaving the artifact: {}", link.display()));
    let mut depth = link
        .parent()
        .and_then(|p| p.strip_prefix(root).ok())
        .ok_or_else(refused)?
        .components()
        .count();
    for part in target.components() {
        match part {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => depth = depth.checked_sub(1).ok_or_else(refused)?,
            _ => return Err(refused()),
        }
    }
    if !link.canonicalize()?.starts_with(root.canonicalize()?) {
        return Err(refused());
    }
    Ok(target)
}

/// Reject hidden files, symlinks, sockets and devices, unless the policy is for
/// an application. Root directories named
/// by the policy are neither read nor copied.
fn visit(
    root: &Path,
    source: &Path,
    dest: Option<&Path>,
    depth: usize,
    policy: &Policy,
    total: &mut Inventory,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(invalid("artifact nesting limit exceeded"));
    }
    real_dir(source)?;
    for item in fs::read_dir(source)? {
        let item = item?;
        let name = item.file_name();
        let name_str = name
            .to_str()
            .ok_or_else(|| invalid("non UTF-8 artifact path"))?;
        let path = item.path();
        let meta = fs::symlink_metadata(&path)?;
        if depth == 0 && meta.is_dir() && policy.excluded.iter().any(|n| n == name_str) {
            continue;
        }
        if !policy.application && name_str.starts_with('.') {
            return Err(invalid(format!("hidden artifact path: {name_str}")));
        }
        let target = dest.map(|d| d.join(&name));
        if meta.is_dir() {
            if let Some(t) = &target {
                fs::create_dir(t)?;
            }
            visit(root, &path, target.as_deref(), depth + 1, policy, total)?;
        } else if policy.application && meta.file_type().is_symlink() {
            let to = inner_link(root, &path)?;
            total.files += 1;
            if total.files > MAX_FILES {
                return Err(invalid("artifact size limit exceeded"));
            }
            if let Some(t) = target {
                symlink(to, t)?;
            }
        } else if meta.is_file() {
            total.files = total
                .files
                .checked_add(1)
                .ok_or_else(|| invalid("file count overflow"))?;
            total.bytes = total
                .bytes
                .checked_add(meta.len())
                .ok_or_else(|| invalid("byte count overflow"))?;
            if total.files > MAX_FILES || total.bytes > MAX_BYTES {
                return Err(invalid("artifact size limit exceeded"));
            }
            if let Some(t) = target {
                // Refuse existing destination paths; the staging directory is exclusively owned.
                let mut input = File::open(&path)?;
                // A link swapped in since the check must not be followed out.
                if !fs::read_link(format!("/proc/self/fd/{}", input.as_raw_fd()))?.starts_with(root)
                {
                    return Err(invalid("artifact changed during copy"));
                }
                let mut output = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(match meta.permissions().mode() & 0o111 {
                        0 => 0o644,
                        _ if policy.application => 0o755,
                        _ => 0o644,
                    })
                    .open(t)?;
                let copied = io::copy(&mut input, &mut output)?;
                if copied != meta.len() {
                    return Err(invalid("artifact changed during copy"));
                }
                output.sync_all()?;
            }
        } else {
            return Err(invalid(format!(
                "unsupported artifact entry: {}",
                path.display()
            )));
        }
    }
    if let Some(d) = dest {
        sync_dir(d)?;
    }
    Ok(())
}

pub fn inspect(source: &Path, policy: &Policy) -> Result<Inventory> {
    real_dir(source)?;
    check_index(source)?;
    let mut total = Inventory::default();
    visit(source, source, None, 0, policy, &mut total)?;
    Ok(total)
}

/// Exclusive lock across all mutations; after process death the lock is left
/// behind intentionally. An operator must reconcile before removing it.
struct Lock(PathBuf);
impl Lock {
    fn acquire(root: &Path) -> Result<Self> {
        let p = root.join(".nidril-lock");
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&p)?;
        Ok(Self(p))
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn open_root(root: &Path) -> Result<PathBuf> {
    real_dir(root)?;
    let root = root.canonicalize()?;
    let releases = root.join("releases");
    if exists(&releases)? {
        real_dir(&releases)?;
    }
    Ok(root)
}

fn read_pointer(root: &Path, name: &str) -> Result<Option<Revision>> {
    let p = root.join(name);
    if !exists(&p)? {
        return Ok(None);
    }
    let link = fs::read_link(p)?;
    let rev = link
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or_else(|| invalid("invalid release pointer"))?
        .parse::<Revision>()
        .map_err(|e| invalid(e.to_string()))?;
    if link != Path::new("releases").join(rev.as_str()) {
        return Err(invalid("pointer must reference a local release"));
    }
    let release = root.join(&link);
    real_dir(&root.join("releases"))?;
    real_dir(&release)?;
    check_index(&release)?;
    Ok(Some(rev))
}

pub fn status(root: &Path) -> Result<Status> {
    let root = open_root(root)?;
    Ok(Status {
        current: read_pointer(&root, "current")?,
        previous: read_pointer(&root, "previous")?,
    })
}

/// Something an interrupted mutation left behind. Nothing is removed here: an
/// operator checks the actual state first.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Leftover {
    Lock,
    PointerTemp(String),
    Staging(String),
}

pub fn leftovers(root: &Path) -> Result<Vec<Leftover>> {
    let root = open_root(root)?;
    let mut found = Vec::new();
    if exists(&root.join(".nidril-lock"))? {
        found.push(Leftover::Lock);
    }
    for name in [".current.new", ".previous.new"] {
        if exists(&root.join(name))? {
            found.push(Leftover::PointerTemp(name.into()));
        }
    }
    let releases = root.join("releases");
    if exists(&releases)? {
        for item in fs::read_dir(releases)? {
            let name = item?.file_name().to_string_lossy().into_owned();
            if name.starts_with(".stage-") {
                found.push(Leftover::Staging(name));
            }
        }
    }
    found.sort();
    Ok(found)
}

/// One line of the deployment journal.
#[derive(Debug, PartialEq, Eq)]
pub struct Event {
    pub at: u64,
    pub action: String,
    pub revision: Revision,
}

const MAX_EVENTS: usize = 1000;
const ACTIONS: [&str; 5] = [
    "deploy_requested",
    "deploy_activated",
    "stage_failed",
    "rollback_requested",
    "rollback_activated",
];

/// The most recent journal entries, oldest first. A torn or foreign line is
/// skipped: one bad write must not hide the rest.
pub fn history(root: &Path) -> Result<Vec<Event>> {
    let journal = open_root(root)?.join("audit.log");
    if !exists(&journal)? {
        return Ok(Vec::new());
    }
    if !fs::symlink_metadata(&journal)?.is_file() {
        return Err(invalid("journal is not a regular file"));
    }
    let bytes = fs::read(journal)?;
    let mut events: Vec<Event> = String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let at = fields.next()?.parse().ok()?;
            let action = fields.next().filter(|a| ACTIONS.contains(a))?.to_string();
            let revision = fields.next()?.parse().ok()?;
            fields.next().is_none().then_some(Event {
                at,
                action,
                revision,
            })
        })
        .collect();
    events.drain(..events.len().saturating_sub(MAX_EVENTS));
    Ok(events)
}

fn sync_dir(path: &Path) -> Result<()> {
    File::open(path)?.sync_all()
}

fn already_exists() -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        "revision already exists; use rollback for an earlier release",
    )
}

fn same_tree(a: &Path, b: &Path) -> Result<bool> {
    let names = |dir: &Path| -> Result<Vec<_>> {
        let mut names = fs::read_dir(dir)?
            .map(|item| item.map(|i| i.file_name()))
            .collect::<Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    };
    let list = names(a)?;
    if list != names(b)? {
        return Ok(false);
    }
    for name in list {
        let (left, right) = (a.join(&name), b.join(&name));
        let kind = fs::symlink_metadata(&left)?.file_type();
        let other = fs::symlink_metadata(&right)?.file_type();
        let same = if kind.is_dir() && other.is_dir() {
            same_tree(&left, &right)?
        } else if kind.is_symlink() && other.is_symlink() {
            fs::read_link(&left)? == fs::read_link(&right)?
        } else {
            kind.is_file() && other.is_file() && fs::read(&left)? == fs::read(&right)?
        };
        if !same {
            return Ok(false);
        }
    }
    Ok(true)
}

fn set_pointer(root: &Path, name: &str, rev: &Revision) -> Result<()> {
    let tmp = root.join(format!(".{name}.new"));
    symlink(Path::new("releases").join(rev.as_str()), &tmp)?;
    let outcome = fs::rename(&tmp, root.join(name));
    if outcome.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    outcome
}

fn audit(root: &Path, action: &str, rev: &Revision) -> Result<()> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(root.join("audit.log"))?;
    // Only controlled action strings and validated revision; never dump environment.
    writeln!(f, "{now}\t{action}\t{rev}")?;
    f.sync_all()
}

/// Publish from a dedicated build directory. Never overwrite an immutable release.
/// Fail-closed on preflight and audit errors. On errors after pointer activation,
/// inspect actual status; an audit or fsync error may leave the new release active.
pub fn deploy(root: &Path, source: &Path, revision: &Revision, policy: &Policy) -> Result<Status> {
    let planned = inspect(source, policy)?;
    let root = open_root(root)?;
    let source = source.canonicalize()?;
    if root.starts_with(&source) || source.starts_with(&root) {
        return Err(invalid("build and deployment roots must be disjoint"));
    }
    let _lock = Lock::acquire(&root)?;
    let before = status(&root)?;
    let releases = root.join("releases");
    if !exists(&releases)? {
        fs::create_dir(&releases)?;
    }
    let final_path = releases.join(revision.as_str());
    if before.current.as_ref() == Some(revision) {
        return Err(already_exists());
    }
    // Refuse before staging: a leftover pointer would strand the new release.
    for name in [".current.new", ".previous.new"] {
        if exists(&root.join(name))? {
            return Err(invalid("interrupted activation; run doctor first"));
        }
    }
    audit(&root, "deploy_requested", revision)?;
    let staging = releases.join(format!(".stage-{revision}"));
    fs::create_dir(&staging)?;
    let staged = (|| {
        let mut copied = Inventory::default();
        visit(&source, &source, Some(&staging), 0, policy, &mut copied)?;
        if copied != planned
            || inspect(
                &staging,
                &Policy {
                    excluded: Vec::new(),
                    application: policy.application,
                },
            )? != planned
        {
            return Err(invalid("staged artifact differs from plan"));
        }
        if exists(&final_path)? {
            // Left by a failed activation, or an earlier release: take it up
            // again only if it is byte for byte what would be published.
            if !same_tree(&staging, &final_path)? {
                return Err(already_exists());
            }
            fs::remove_dir_all(&staging)?;
        } else {
            fs::rename(&staging, &final_path)?;
        }
        sync_dir(&releases)
    })();
    if let Err(e) = staged {
        let _ = fs::remove_dir_all(&staging);
        let _ = audit(&root, "stage_failed", revision);
        return Err(e);
    }

    if let Some(ref previous) = before.current {
        set_pointer(&root, "previous", previous)?;
        sync_dir(&root)?;
    }
    // Atomic visibility point: nginx resolves current, not the staging directory.
    set_pointer(&root, "current", revision)?;
    sync_dir(&root)?;
    let after = status(&root)?;
    if after.current.as_ref() != Some(revision) {
        return Err(invalid(
            "activation unconfirmed; reconcile release pointers",
        ));
    }
    audit(&root, "deploy_activated", revision)?;
    Ok(after)
}

/// Roll back to the exact previous release. Deliberately preserves the failed
/// release for diagnosis and never touches databases or NixOS generations.
pub fn rollback(root: &Path) -> Result<Status> {
    roll_back(root, None)
}

/// Remove old releases, keeping the live one, the one to roll back to, and the
/// `keep` most recently activated besides. Returns how many were removed.
pub fn prune(root: &Path, keep: usize) -> Result<usize> {
    let events = history(root)?;
    let root = open_root(root)?;
    let _lock = Lock::acquire(&root)?;
    let live = status(&root)?;
    let mut kept: Vec<Revision> = live.current.into_iter().chain(live.previous).collect();
    let mut others = 0;
    for event in events.iter().rev() {
        if others == keep {
            break;
        }
        if event.action == "deploy_activated" && !kept.contains(&event.revision) {
            kept.push(event.revision.clone());
            others += 1;
        }
    }
    let releases = root.join("releases");
    let mut removed = 0;
    for entry in fs::read_dir(&releases)? {
        let entry = entry?;
        // Only complete releases: what an interrupted mutation left is not ours.
        let Some(revision) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<Revision>().ok())
        else {
            continue;
        };
        if entry.file_type()?.is_dir() && !kept.contains(&revision) {
            fs::remove_dir_all(entry.path())?;
            removed += 1;
        }
    }
    sync_dir(&releases)?;
    Ok(removed)
}

/// Take down a first release, one with nothing to roll back to. The release is
/// kept on disk.
pub fn withdraw(root: &Path, expected: &Revision) -> Result<Status> {
    let root = open_root(root)?;
    let _lock = Lock::acquire(&root)?;
    let before = status(&root)?;
    if before.current.as_ref() != Some(expected) || before.previous.is_some() {
        return Err(invalid("only a first release can be withdrawn"));
    }
    audit(&root, "withdraw_requested", expected)?;
    fs::remove_file(root.join("current"))?;
    sync_dir(&root)?;
    status(&root)
}

/// Roll back only while `expected` is still the live revision, checked under
/// the lock: repeating a rollback must not undo it.
pub fn rollback_from(root: &Path, expected: &Revision) -> Result<Status> {
    roll_back(root, Some(expected))
}

fn roll_back(root: &Path, expected: Option<&Revision>) -> Result<Status> {
    let root = open_root(root)?;
    let _lock = Lock::acquire(&root)?;
    let before = status(&root)?;
    let old = before.current.ok_or_else(|| invalid("no active release"))?;
    if expected.is_some_and(|wanted| *wanted != old) {
        return Err(invalid("live release is not the one to roll back"));
    }
    let target = before
        .previous
        .ok_or_else(|| invalid("no rollback release"))?;
    if old == target {
        return Err(invalid(
            "rollback target equals current; reconcile pointers",
        ));
    }
    audit(&root, "rollback_requested", &target)?;
    set_pointer(&root, "current", &target)?;
    sync_dir(&root)?;
    set_pointer(&root, "previous", &old)?;
    sync_dir(&root)?;
    let after = status(&root)?;
    audit(&root, "rollback_activated", &target)?;
    Ok(after)
}
