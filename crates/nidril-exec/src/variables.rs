//! Variables of applications. The value comes sealed for the host: this program
//! passes it on and cannot read it.

use std::{
    fmt, fs, io,
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// A public key and a tag around at least nothing, and around the longest value.
const SEALED: std::ops::RangeInclusive<usize> = 108..=2840;
const ANSWERED_WITHIN: Duration = Duration::from_secs(20);
const ASKED_EVERY: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Variable {
    application: String,
    name: String,
    /// `None` removes it.
    sealed: Option<String>,
}

fn is_variable(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_sealed(text: &str) -> bool {
    SEALED.contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl Variable {
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        let (application, name, sealed) = match words {
            ["set", application, name, sealed] if is_sealed(sealed) => {
                (application, name, Some((*sealed).into()))
            }
            ["unset", application, name] => (application, name, None),
            _ => return None,
        };
        (super::is_name(application) && is_variable(name)).then(|| Self {
            application: (*application).into(),
            name: (*name).into(),
            sealed,
        })
    }

    pub fn application(&self) -> &str {
        &self.application
    }

    /// Leave it for the service that holds the key, and wait for what it says.
    pub(crate) fn pass(&self, directory: &Path) -> Result<String, String> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos());
        let id = format!("{now}-{}", COUNT.fetch_add(1, Ordering::Relaxed));
        let draft = directory.join("drafts").join(&id);
        fs::write(&draft, format!("{self}\n"))
            .and_then(|()| fs::rename(&draft, directory.join("inbox").join(&id)))
            .map_err(|e| format!("not passed on: {}", e.kind()))?;
        let answer = directory.join("done").join(&id);
        let start = Instant::now();
        while start.elapsed() < ANSWERED_WITHIN {
            match fs::read_to_string(&answer) {
                Ok(text) => {
                    return match text.trim_end().split_once('\n') {
                        Some(("ok", said)) => Ok(said.into()),
                        Some(("failed", reason)) => Err(reason.into()),
                        _ => Err("the answer is not readable".into()),
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => sleep(ASKED_EVERY),
                Err(e) => return Err(format!("the answer is not readable: {}", e.kind())),
            }
        }
        Err("no answer in time: look at the variables before asking again".into())
    }
}

impl fmt::Display for Variable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            application, name, ..
        } = self;
        match &self.sealed {
            Some(sealed) => write!(f, "set {application} {name} {sealed}"),
            None => write!(f, "unset {application} {name}"),
        }
    }
}
