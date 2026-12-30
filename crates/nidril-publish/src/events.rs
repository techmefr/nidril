//! Who may ask for a publication.

use crate::{config::Config, config::Secrets, digest};
use aws_lc_rs::hmac;
use nidril_core::Revision;

#[derive(Debug, Eq, PartialEq)]
pub enum Event {
    /// A commit of the approved branch.
    Git(Revision),
    /// The content changed: publish the branch again.
    Content(String),
    /// An operator brings a release over from another environment.
    Promote(Revision),
}

#[derive(Debug, Eq, PartialEq)]
pub enum Rejected {
    /// No valid signature or token.
    Forged,
    /// Authentic, but not something to publish.
    Ignored,
}

impl Event {
    /// The same delivery gives the same key, so a replay makes no second job.
    pub fn key(&self) -> String {
        match self {
            Self::Git(commit) => format!("git {commit}"),
            Self::Content(seed) => format!("content {seed}"),
            Self::Promote(release) => format!("promote {release}"),
        }
    }

    /// A GitHub, Gitea or Forgejo push, signed with the shared secret.
    pub fn git(
        config: &Config,
        secrets: &Secrets,
        signature: Option<&str>,
        body: &str,
    ) -> Result<Self, Rejected> {
        let tag = signature
            .and_then(|s| s.strip_prefix("sha256="))
            .and_then(from_hex)
            .ok_or(Rejected::Forged)?;
        let key = hmac::Key::new(hmac::HMAC_SHA256, &secrets.webhook);
        hmac::verify(&key, body.as_bytes(), &tag).map_err(|_| Rejected::Forged)?;
        Self::push(config, body, "/repository/full_name")
    }

    /// A GitLab push. GitLab does not sign: it repeats the shared secret.
    pub fn gitlab(
        config: &Config,
        secrets: &Secrets,
        token: &str,
        body: &str,
    ) -> Result<Self, Rejected> {
        same_secret(&secrets.webhook, token.as_bytes())?;
        Self::push(config, body, "/project/path_with_namespace")
    }

    /// The commit a push puts on the approved branch of the configured
    /// repository, named at `repository` in the body.
    fn push(config: &Config, body: &str, repository: &str) -> Result<Self, Rejected> {
        let push: serde_json::Value = serde_json::from_str(body).map_err(|_| Rejected::Ignored)?;
        let branch = format!("refs/heads/{}", config.branch);
        let named = push.pointer(repository).and_then(|name| name.as_str());
        if push["ref"] != branch.as_str() || named != Some(config.repository.as_str()) {
            return Err(Rejected::Ignored);
        }
        push["after"]
            .as_str()
            .and_then(|after| after.parse::<Revision>().ok())
            // A deleted branch is announced with a commit of zeros.
            .filter(|commit| commit.as_str().bytes().any(|b| b != b'0'))
            .map(Self::Git)
            .ok_or(Rejected::Ignored)
    }

    /// A content system call, carrying its own token.
    pub fn content(
        secrets: &Secrets,
        authorization: Option<&str>,
        body: &str,
    ) -> Result<Self, Rejected> {
        let expected = secrets.cms.as_ref().ok_or(Rejected::Forged)?;
        let given = authorization
            .and_then(|a| a.strip_prefix("Bearer "))
            .ok_or(Rejected::Forged)?;
        same_secret(expected, given.as_bytes())?;
        Ok(Self::Content(digest(body.as_bytes())))
    }
}

/// Compared as tags of one key: the time taken says nothing of the secret.
fn same_secret(expected: &[u8], given: &[u8]) -> Result<(), Rejected> {
    let key = hmac::Key::new(hmac::HMAC_SHA256, expected);
    let tag = hmac::sign(&key, expected);
    hmac::verify(&key, given, tag.as_ref()).map_err(|_| Rejected::Forged)
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}
