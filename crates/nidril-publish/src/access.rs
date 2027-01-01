//! Who outside the private networks may see a preview: a person by a link that
//! expires, a machine by a token of the project. Only digests are kept.

use crate::{config::Config, digest, hex, Outcome};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const HOUR: u64 = 3600;
pub const LINK_HOURS: u64 = 72;
const LINK_MOST: u64 = 30 * 24;
pub const TOKEN_DAYS: u64 = 90;
const TOKEN_MOST: u64 = 365;
const MOST: usize = 200;

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Grant {
    id: u64,
    /// One preview for a link, all of them for a token.
    preview: Option<String>,
    digest: String,
    until: u64,
}

#[derive(Default, Deserialize, Serialize)]
struct Grants {
    last: u64,
    open: Vec<Grant>,
}

pub struct Access<'a> {
    config: &'a Config,
}

fn now() -> Outcome<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

impl Grant {
    fn told(&self) -> String {
        match &self.preview {
            Some(preview) => format!("{} link preview={preview} until={}", self.id, self.until),
            None => format!("{} token until={}", self.id, self.until),
        }
    }
}

impl<'a> Access<'a> {
    pub fn new(config: &'a Config) -> Self {
        Self { config }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.config.state.join(name)
    }

    fn read(&self) -> Outcome<Grants> {
        match fs::read(self.file("access.json")) {
            Ok(json) => Ok(serde_json::from_slice(&json)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Grants::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Change what is open, one at a time, and say so in the journal first.
    fn change<T>(
        &self,
        change: impl FnOnce(&mut Grants, u64) -> Outcome<(T, Vec<String>)>,
    ) -> Outcome<T> {
        let lock = File::create(self.file("access.lock"))?;
        rustix::fs::flock(&lock, rustix::fs::FlockOperation::LockExclusive)?;
        let mut grants = self.read()?;
        let now = now()?;
        grants.open.retain(|grant| grant.until > now);
        let (told, lines) = change(&mut grants, now)?;
        for line in lines {
            self.note(now, &line)?;
        }
        let next = self.file("access.json.next");
        let mut file = File::create(&next)?;
        file.write_all(&serde_json::to_vec(&grants)?)?;
        file.sync_all()?;
        fs::rename(&next, self.file("access.json"))?;
        Ok(told)
    }

    fn note(&self, now: u64, line: &str) -> Outcome<()> {
        let mut log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.file("access.log"))?;
        log.write_all(format!("{now} {line}\n").as_bytes())?;
        Ok(())
    }

    fn open(&self, preview: Option<String>, seconds: u64, by: &str) -> Outcome<String> {
        let mut secret = [0; 32];
        aws_lc_rs::rand::fill(&mut secret).map_err(|_| "no randomness available")?;
        let secret = hex(&secret);
        let kept = digest(secret.as_bytes());
        self.change(|grants, now| {
            if grants.open.len() >= MOST {
                return Err("too many accesses are open: revoke one first".into());
            }
            grants.last += 1;
            let grant = Grant {
                id: grants.last,
                preview,
                digest: kept,
                until: now + seconds,
            };
            let line = format!("opened {} by={by}", grant.told());
            grants.open.push(grant);
            Ok(((), vec![line]))
        })?;
        Ok(secret)
    }

    /// The address to give to a person. It is shown once.
    pub fn link(&self, preview: &str, hours: u64, by: &str) -> Outcome<String> {
        let previews = self.config.previews.as_ref().ok_or("previews are off")?;
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if preview.is_empty()
            || !preview.chars().all(plain)
            || !previews.root.join(preview).join("current").exists()
        {
            return Err("no such preview".into());
        }
        if !(1..=LINK_MOST).contains(&hours) {
            return Err(format!("a link lasts from 1 to {LINK_MOST} hours").into());
        }
        let secret = self.open(Some(preview.into()), hours * HOUR, by)?;
        let scheme = if previews.secure { "https" } else { "http" };
        Ok(format!(
            "{scheme}://{}/.nidril/open?token={secret}",
            previews.address(preview)
        ))
    }

    /// For a machine: every preview of this project. It is shown once.
    pub fn token(&self, days: u64, by: &str) -> Outcome<String> {
        self.config.previews.as_ref().ok_or("previews are off")?;
        if !(1..=TOKEN_MOST).contains(&days) {
            return Err(format!("a token lasts from 1 to {TOKEN_MOST} days").into());
        }
        self.open(None, days * 24 * HOUR, by)
    }

    pub fn revoke(&self, id: u64, by: &str) -> Outcome<()> {
        self.change(|grants, _| {
            let at = grants.open.iter().position(|grant| grant.id == id);
            let grant = grants.open.remove(at.ok_or("no such access is open")?);
            Ok(((), vec![format!("revoked {} by={by}", grant.told())]))
        })
    }

    /// A branch of the same name, later, is not open to who saw this one.
    pub(crate) fn forget(&self, preview: &str) -> Outcome<()> {
        let of = |grant: &Grant| grant.preview.as_deref() == Some(preview);
        if !self.read()?.open.iter().any(of) {
            return Ok(());
        }
        self.change(|grants, _| {
            let (gone, kept) = std::mem::take(&mut grants.open).into_iter().partition(of);
            grants.open = kept;
            let gone: Vec<Grant> = gone;
            let told = |grant: &Grant| format!("revoked {} by=preview-removed", grant.told());
            Ok(((), gone.iter().map(told).collect()))
        })
    }

    pub fn list(&self) -> Outcome<Vec<String>> {
        let now = now()?;
        let open = self.read()?.open;
        Ok(open
            .iter()
            .filter(|grant| grant.until > now)
            .map(Grant::told)
            .collect())
    }

    pub fn log(&self) -> Outcome<String> {
        match fs::read_to_string(self.file("access.log")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            log => Ok(log.unwrap_or_default()),
        }
    }

    fn find(&self, preview: &str, secret: &str, is_link: bool) -> Outcome<Option<(Grant, u64)>> {
        if secret.len() != 64 || preview.is_empty() {
            return Ok(None);
        }
        let now = now()?;
        // Compared as digests: the time taken says nothing of the secret.
        let digest = digest(secret.as_bytes());
        let fits = |grant: &Grant| match &grant.preview {
            Some(one) => is_link && one == preview,
            None => !is_link,
        };
        let found = self
            .read()?
            .open
            .into_iter()
            .find(|grant| grant.until > now && grant.digest == digest && fits(grant));
        Ok(found.map(|grant| {
            let left = grant.until - now;
            (grant, left)
        }))
    }

    /// Whether this request may see the preview. Anything unreadable refuses.
    pub(crate) fn allows(&self, preview: &str, cookie: &str, token: &str) -> bool {
        [(cookie, true), (token, false)]
            .into_iter()
            .any(|(secret, is_link)| matches!(self.find(preview, secret, is_link), Ok(Some(_))))
    }

    /// Someone follows a link: what their browser keeps, for as long as it lasts.
    pub(crate) fn enter(&self, preview: &str, secret: &str) -> Option<String> {
        let (grant, left) = self.find(preview, secret, true).ok()??;
        self.note(now().ok()?, &format!("used {}", grant.told()))
            .ok()?;
        let secure = self.config.previews.as_ref()?.secure;
        Some(format!(
            "nidril_preview={secret}; Path=/; Max-Age={left}; HttpOnly; SameSite=Lax{}",
            if secure { "; Secure" } else { "" }
        ))
    }
}
