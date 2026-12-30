use crate::Outcome;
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
    /// What `git clone` is given.
    pub source: String,
    /// The build command and its arguments, run in the checked out tree.
    /// Empty: found from the lock file.
    #[serde(default)]
    pub build: Vec<String>,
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
        Ok(config)
    }
}

/// Read from files given by the operator, never from the configuration.
#[derive(Clone)]
pub struct Secrets {
    pub webhook: Vec<u8>,
    pub cms: Option<Vec<u8>>,
    /// Handed to the build under these variable names.
    pub build: BTreeMap<String, String>,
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
        Ok(Self {
            webhook: read("webhook")?.ok_or("no webhook secret")?,
            cms: read("cms")?,
            build: BTreeMap::new(),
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
        Ok(self)
    }
}
