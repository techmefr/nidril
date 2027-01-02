use crate::Outcome;
use nidril_core::environment_file::{import, is_public};
use serde::Deserialize;
use std::{collections::BTreeMap, fs, net::SocketAddr, path::Path, path::PathBuf};

/// Everything that is not secret.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Where events are received. Keep it on the loopback, behind a TLS proxy.
    pub listen: SocketAddr,
    /// `owner/name`, as the forge sends it.
    pub repository: String,
    /// The only branch whose commits are published.
    pub branch: String,
    /// Publish only when an operator asks: events are answered and ignored.
    #[serde(default)]
    pub manual: bool,
    /// The deployment root of another environment, releases are promoted from.
    #[serde(default)]
    pub promote_from: Option<PathBuf>,
    /// Leave a release that is not served as expected, for an operator to undo.
    #[serde(default)]
    pub manual_rollback: bool,
    /// Must pass after a release is activated, or it is not kept.
    #[serde(default)]
    pub readiness: Vec<Probe>,
    /// Asked at any time by `health`; a failure changes nothing.
    #[serde(default)]
    pub liveness: Vec<Probe>,
    /// For a server application: run, without a shell, each time the live
    /// release changes. The release is then judged by the readiness probes.
    #[serde(default)]
    pub restart: Vec<String>,
    /// How long a restarted application has to pass them.
    #[serde(default = "start_seconds")]
    pub start_seconds: u64,
    /// The longest one probe may take.
    #[serde(default = "probe_seconds")]
    pub probe_seconds: u64,
    /// What `git clone` is given.
    pub source: String,
    /// What git calls in place of `ssh`: it holds the key of this repository and
    /// the only one its forge may answer with.
    #[serde(default)]
    pub reader: Option<PathBuf>,
    /// The build command and its arguments, run in the checked out tree.
    /// Empty: found from the lock file.
    #[serde(default)]
    pub build: Vec<String>,
    /// The script of `package.json` that builds, when it is found from the lock file.
    #[serde(default)]
    pub script: Option<String>,
    /// Runs the build apart from the rest of the host: followed by the checkout, then
    /// by the build. Empty: as this account.
    #[serde(default)]
    pub isolate: Vec<String>,
    /// Where the site lives in the repository; the build runs there.
    #[serde(default)]
    pub directory: PathBuf,
    /// Publish a push only if it changes one of these. Empty: every push.
    #[serde(default)]
    pub paths: Vec<PathBuf>,
    /// The directory the build writes, relative to `directory`.
    #[serde(default = "output")]
    pub output: PathBuf,
    pub timeout_seconds: u64,
    /// The deployment root that is served.
    pub root: PathBuf,
    /// Where the queue, the checkouts and the build logs live.
    pub state: PathBuf,
    /// Where what became of each commit is written, for the forge to be told.
    #[serde(default)]
    pub statuses: Option<PathBuf>,
    /// Where the latest publications and their journals are written.
    #[serde(default)]
    pub builds: Option<PathBuf>,
    /// Who may ask for a publication by a secret address: a name, and the SHA-256 of
    /// what it carries.
    #[serde(default)]
    pub hooks: BTreeMap<String, String>,
    /// Where the console leaves its requests about publications.
    #[serde(default)]
    pub desk: Option<PathBuf>,
    /// What to do before a release is served. A preview does none of it.
    #[serde(default)]
    pub before: Option<Before>,
    /// What to do once a release is served to everyone. A preview does none of it.
    #[serde(default)]
    pub after: Option<After>,
    /// Where the host says until when the variables it is given are good.
    #[serde(default)]
    pub ends: Option<PathBuf>,
    /// Publish every other branch of the repository beside the live site.
    #[serde(default)]
    pub previews: Option<Previews>,
    /// Show each release to a growing share of the visitors.
    #[serde(default)]
    pub stages: Option<Stages>,
    /// Keep each page open on the release that served it. Without it, everything
    /// is asked of the live one.
    #[serde(default)]
    pub pages: Option<Pages>,
    /// Let the web server answer with copies of these pages.
    #[serde(default)]
    pub copies: Option<Copies>,
    /// The server publishing `root/current`, plain HTTP.
    pub check: SocketAddr,
    /// The `Host` header it expects.
    pub check_host: String,
    /// Old releases kept besides the live one and the one before it.
    #[serde(default = "keep")]
    pub keep_releases: usize,
    /// Directories at the top of the artifact that are never published.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// The whole environment of the build, besides `PATH` and `HOME`.
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
    /// Secrets the build needs: variable name to file name in the secrets
    /// directory. Their values are searched for in the artifact.
    #[serde(default)]
    pub secret_environment: BTreeMap<String, String>,
}

fn output() -> PathBuf {
    "dist".into()
}

fn start_seconds() -> u64 {
    30
}

fn probe_seconds() -> u64 {
    5
}

/// Where pushed branches are published, each under its own name.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Previews {
    /// One directory per branch: `root/<name>/current` is served.
    pub root: PathBuf,
    /// A preview answers `<name>.<host>`.
    pub host: String,
    /// More branches than this are refused.
    #[serde(default = "previews_max")]
    pub max: usize,
    /// Without a push for this long, a preview is removed.
    #[serde(default = "previews_days")]
    pub days: u64,
    /// What builds a branch, when it is not what builds the live one: a build
    /// that reads secrets by itself has to be given others.
    #[serde(default)]
    pub build: Vec<String>,
    /// For a server application: run, without a shell, followed by `start` or
    /// `stop` and the name of the preview.
    #[serde(default)]
    pub run: Vec<String>,
    /// The server answering for the previews, when it is not the same.
    #[serde(default)]
    pub check: Option<SocketAddr>,
    /// Between the name of a preview and the host: "--" keeps one level, which the
    /// certificate of the parent domain covers.
    #[serde(default = "dot")]
    pub separator: String,
    /// Whether they are served over TLS.
    #[serde(default)]
    pub secure: bool,
}

/// How a release of a server application takes the place of the live one.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stages {
    /// Hundredths of the visitors, growing, up to 100.
    pub steps: Vec<u8>,
    /// Go to the next step after this long. Without it, only when asked.
    #[serde(default)]
    pub minutes: Option<u64>,
    /// Where the release under way lives, and who is sent to it.
    pub root: PathBuf,
    /// Run, without a shell, followed by `start` or `stop`.
    pub run: Vec<String>,
    /// Where the release under way answers.
    pub check: SocketAddr,
    /// What the web server writes of each answer: time, version, status, delay.
    pub log: PathBuf,
    /// Where the console leaves its requests, and reads the state.
    pub desk: PathBuf,
}

/// Run from a release before it is served. A failure leaves the live one.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Before {
    /// Where the release to come is put meanwhile.
    pub root: PathBuf,
    /// Run without a shell.
    pub run: Vec<String>,
    /// What it said, for the journal of the publication.
    pub log: PathBuf,
    pub seconds: u64,
}

/// Run from a release once it is served. A failure changes nothing of it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct After {
    /// Run without a shell.
    pub run: Vec<String>,
    /// What it said, for the journal of the publication.
    pub log: PathBuf,
    pub seconds: u64,
}

/// How long the pages of a replaced release go on with it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pages {
    pub minutes: u64,
    /// Where the old release lives, and whose pages are sent to it.
    pub root: PathBuf,
    /// Run, without a shell, followed by `start` or `stop`.
    pub run: Vec<String>,
    /// Where the old release answers.
    pub check: SocketAddr,
    /// Where the console leaves its requests, and reads the state.
    pub desk: PathBuf,
}

/// The pages whose copies are kept, and how they are made again.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Copies {
    /// A copy older than this is made again, behind whoever asks for it.
    pub seconds: u64,
    /// Each stands for the page and those beneath it; `/` for the home page alone.
    pub paths: Vec<String>,
    /// Where the web server finds which copies are in use.
    pub root: PathBuf,
    /// The web server, where asking for a page has it made again.
    pub check: SocketAddr,
    /// What the web server writes of each page it has made: time, status, path.
    pub log: PathBuf,
    /// Where the console leaves its requests, and reads the state.
    pub desk: PathBuf,
}

impl Stages {
    fn is_growing(&self) -> bool {
        self.steps.len() > 1
            && self.steps[0] > 0
            && self.steps.last() == Some(&100)
            && self.steps.windows(2).all(|pair| pair[0] < pair[1])
    }
}

impl Previews {
    /// Where a preview answers.
    pub(crate) fn address(&self, name: &str) -> String {
        format!("{name}{}{}", self.separator, self.host)
    }

    pub(crate) fn command(&self, verb: &str, name: &str) -> Vec<String> {
        let words = [verb.to_string(), name.to_string()];
        let is_set = !self.run.is_empty();
        self.run
            .iter()
            .cloned()
            .chain(words.into_iter().filter(|_| is_set))
            .collect()
    }
}

fn dot() -> String {
    ".".into()
}

fn previews_days() -> u64 {
    30
}

fn previews_max() -> usize {
    5
}

/// One way to ask whether what was published works.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Probe {
    /// Something accepts a connection there.
    Tcp { address: SocketAddr },
    /// The server answers 200 for this path.
    Http { path: String },
    /// This program, without a shell, ends with success.
    Command { run: Vec<String> },
}

fn keep() -> usize {
    3
}

impl Config {
    pub fn load(path: &Path) -> Outcome<Self> {
        let config: Self = serde_json::from_slice(&fs::read(path)?)?;
        if config.timeout_seconds == 0 {
            return Err("timeout_seconds is required".into());
        }
        let inside = |path: &PathBuf| {
            path.components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        };
        if !inside(&config.output) || !inside(&config.directory) {
            return Err("output and directory must stay inside the tree".into());
        }
        if !config
            .paths
            .iter()
            .all(|p| !p.as_os_str().is_empty() && inside(p))
        {
            return Err("paths are relative to the repository".into());
        }
        let empty = |probe: &Probe| matches!(probe, Probe::Command { run } if run.is_empty());
        if config.readiness.iter().chain(&config.liveness).any(empty) {
            return Err("a command probe needs a program".into());
        }
        if !config.restart.is_empty() && config.readiness.is_empty() {
            return Err("a restarted application needs a readiness probe".into());
        }
        let is_silent = |previews: &Previews| previews.run.is_empty() || previews.check.is_none();
        if !config.restart.is_empty() && config.previews.as_ref().is_some_and(is_silent) {
            return Err("the previews of an application need run and check".into());
        }
        if let Some(stages) = &config.stages {
            if !stages.is_growing() || stages.minutes == Some(0) || stages.run.is_empty() {
                return Err("stages need growing steps up to 100, a delay and a command".into());
            }
            // Anything else would be asked of the live release.
            let is_asked = |probe: &Probe| matches!(probe, Probe::Http { .. });
            if config.restart.is_empty() || !config.readiness.iter().all(is_asked) {
                return Err("stages are for an application with http readiness probes".into());
            }
            if config.manual_rollback {
                return Err("stages put the live release back by themselves".into());
            }
        }
        if !config.are_copies_right() {
            return Err("copies of pages need a delay and paths".into());
        }
        if let Some(pages) = &config.pages {
            if pages.minutes == 0 || pages.run.is_empty() {
                return Err("open pages need a delay and a command".into());
            }
            // Anything else would be asked of the live release.
            let is_asked = |probe: &Probe| matches!(probe, Probe::Http { .. });
            if config.restart.is_empty() || !config.readiness.iter().all(is_asked) {
                return Err("pages are for an application with http readiness probes".into());
            }
            if config.manual_rollback {
                return Err("a release that does not answer would be kept".into());
            }
        }
        Ok(config)
    }

    /// The same, from another branch, under its own name. It gets no secret and no
    /// watched paths, and a site no probe.
    pub(crate) fn preview(&self, previews: &Previews, branch: &str, name: &str) -> Self {
        Self {
            branch: branch.into(),
            root: previews.root.join(name),
            check_host: previews.address(name),
            previews: None,
            stages: None,
            pages: None,
            copies: None,
            statuses: None,
            builds: None,
            hooks: BTreeMap::new(),
            desk: None,
            ends: None,
            before: None,
            after: None,
            restart: previews.command("start", name),
            readiness: match previews.run.is_empty() {
                true => Vec::new(),
                false => self.readiness.clone(),
            },
            check: previews.check.unwrap_or(self.check),
            liveness: Vec::new(),
            paths: Vec::new(),
            secret_environment: BTreeMap::new(),
            build: match previews.build.is_empty() {
                true => self.build.clone(),
                false => previews.build.clone(),
            },
            manual_rollback: false,
            ..self.clone()
        }
    }
}

/// What `SECRET=` holds in a file of variables, if that file says something.
fn given(file: &Path) -> Outcome<Option<Vec<u8>>> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let last = text
        .lines()
        .filter_map(|line| line.strip_prefix("SECRET="))
        .next_back();
    match last.map(str::trim) {
        // One bad value must not stop what is served: the host's own still holds.
        Some(secret) if secret.len() < 16 => {
            eprintln!("the secret given for the forge is too short, and is not used");
            Ok(None)
        }
        secret => Ok(secret.map(Into::into)),
    }
}

/// Read from files given by the operator, never from the configuration.
#[derive(Clone)]
pub struct Secrets {
    pub webhook: Vec<u8>,
    pub cms: Option<Vec<u8>>,
    /// Has pages made again, and nothing else.
    pub refresh: Option<Vec<u8>>,
    /// Handed to the build under these variable names.
    pub build: BTreeMap<String, String>,
    /// Handed to every build, previews too: anyone can read them.
    pub public: BTreeMap<String, String>,
}

impl Secrets {
    /// `webhook` is required, `cms` only if the content system sends events.
    pub fn load(dir: &Path) -> Outcome<Self> {
        let read = |name: &str| -> Outcome<Option<Vec<u8>>> {
            match fs::read_to_string(dir.join(name)) {
                Ok(text) if text.trim().len() >= 16 => Ok(Some(text.trim().into())),
                Ok(_) => Err(format!("{name}: at least 16 characters").into()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.into()),
            }
        };
        // Given from the console, it takes the place of the one the host made.
        let webhook = match given(&dir.join("forge"))? {
            Some(secret) => secret,
            None => read("webhook")?.ok_or("no webhook secret")?,
        };
        Ok(Self {
            webhook,
            cms: read("cms")?,
            refresh: read("refresh")?,
            build: BTreeMap::new(),
            public: BTreeMap::new(),
        })
    }

    /// Also read what `config` hands to the build.
    pub fn with_build(mut self, config: &Config, dir: &Path) -> Outcome<Self> {
        for (variable, file) in &config.secret_environment {
            let value = fs::read_to_string(dir.join(file))?.trim().to_string();
            if value.len() < 16 {
                return Err(format!("{file}: at least 16 characters").into());
            }
            self.build.insert(variable.clone(), value);
        }
        let mut given = BTreeMap::new();
        match fs::read_to_string(dir.join("build")) {
            Ok(text) => import(&mut given, &text)
                .map_err(|line| format!("the variables of the build: line {line} is not read"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
            Err(e) => return Err(e.into()),
        };
        let (public, own): (BTreeMap<_, _>, BTreeMap<_, _>) =
            given.into_iter().partition(|(name, _)| is_public(name));
        self.public = public;
        // What the host itself was told to give prevails.
        for (name, value) in own {
            self.build.entry(name).or_insert(value);
        }
        Ok(self)
    }
}
