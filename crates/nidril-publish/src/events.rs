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
    /// An operator puts online what a preview shows, named by its commit and its
    /// digest. `seed` tells two orders apart.
    Adopt {
        preview: String,
        commit: Revision,
        sealed: Revision,
        seed: u128,
    },
    /// A commit of another branch, published beside the live site.
    Preview { branch: String, commit: Revision },
    /// A branch was deleted: its preview goes. `seed` tells deliveries apart.
    Closed { branch: String, seed: String },
    /// A preview nobody pushed to for too long goes. `seed` tells tries apart.
    Expired { preview: String, seed: u64 },
    /// A release goes from this share of the visitors to the next one.
    Advance { release: Revision, from: u8 },
    /// A release under way is given up.
    Abandon(Revision),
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
            Self::Adopt {
                preview,
                commit,
                sealed,
                seed,
            } => format!("adopt {seed} {commit} {sealed} {preview}"),
            Self::Preview { branch, commit } => format!("preview {commit} {branch}"),
            Self::Closed { branch, seed } => format!("close {seed} {branch}"),
            Self::Expired { preview, seed } => format!("expire {seed} {preview}"),
            Self::Advance { release, from } => format!("advance {from} {release}"),
            Self::Abandon(release) => format!("abandon {release}"),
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

    /// What a push of the configured repository, named at `repository` in the
    /// body, asks for: the approved branch, or a preview of another one.
    fn push(config: &Config, body: &str, repository: &str) -> Result<Self, Rejected> {
        let push: serde_json::Value = serde_json::from_str(body).map_err(|_| Rejected::Ignored)?;
        let named = push.pointer(repository).and_then(|name| name.as_str());
        if named != Some(config.repository.as_str()) {
            return Err(Rejected::Ignored);
        }
        let branch = push["ref"]
            .as_str()
            .and_then(|reference| reference.strip_prefix("refs/heads/"))
            .filter(|branch| plain(branch))
            .ok_or(Rejected::Ignored)?;
        let after = push["after"]
            .as_str()
            .and_then(|after| after.parse::<Revision>().ok())
            .ok_or(Rejected::Ignored)?;
        Self::of_branch(config, branch, after, digest(body.as_bytes()))
    }

    /// What a branch that moved asks for. `seed` tells two deletions apart.
    pub(crate) fn of_branch(
        config: &Config,
        branch: &str,
        after: Revision,
        seed: String,
    ) -> Result<Self, Rejected> {
        if !plain(branch) {
            return Err(Rejected::Ignored);
        }
        // A deleted branch is announced with a commit of zeros.
        let deleted = after.as_str().bytes().all(|b| b == b'0');
        if branch == config.branch {
            return match deleted {
                true => Err(Rejected::Ignored),
                false => Ok(Self::Git(after)),
            };
        }
        if config.previews.is_none() {
            return Err(Rejected::Ignored);
        }
        let branch = branch.to_string();
        Ok(match deleted {
            true => Self::Closed { branch, seed },
            false => Self::Preview {
                branch,
                commit: after,
            },
        })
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

/// The pages a call wants made again. Its token does that, and nothing else.
pub(crate) fn pages_to_make(
    secrets: &Secrets,
    authorization: Option<&str>,
    body: &str,
) -> Result<Vec<String>, Rejected> {
    #[derive(serde::Deserialize)]
    struct Call {
        paths: Vec<String>,
    }
    let expected = secrets.refresh.as_ref().ok_or(Rejected::Forged)?;
    let given = authorization
        .and_then(|a| a.strip_prefix("Bearer "))
        .ok_or(Rejected::Forged)?;
    same_secret(expected, given.as_bytes())?;
    let call: Call = serde_json::from_str(body).map_err(|_| Rejected::Ignored)?;
    Ok(call.paths)
}

/// A branch name that is safe in a command line and in a report.
fn plain(branch: &str) -> bool {
    !branch.is_empty()
        && branch.len() <= 200
        && !branch.starts_with(['-', '/'])
        && !branch.contains("..")
        && branch
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c))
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
