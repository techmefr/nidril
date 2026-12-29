//! Single-use enrolment invitations. Only the digest of a token is kept.

use aws_lc_rs::{
    digest::{digest, SHA256},
    rand::{SecureRandom, SystemRandom},
};
use std::{collections::BTreeMap, fmt};
use time::OffsetDateTime;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InvitationError {
    NoRandomness,
    /// Unknown, already used and expired are indistinguishable to the caller.
    Refused,
}

impl fmt::Display for InvitationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoRandomness => "no randomness available",
            Self::Refused => "invitation refused",
        })
    }
}
impl std::error::Error for InvitationError {}

#[derive(Default)]
pub struct Invitations {
    open: BTreeMap<Vec<u8>, (String, OffsetDateTime)>,
}

impl Invitations {
    /// Return the token once, to be handed to the agent.
    pub fn invite(
        &mut self,
        agent: &str,
        expires_at: OffsetDateTime,
    ) -> Result<String, InvitationError> {
        let mut bytes = [0u8; 32];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| InvitationError::NoRandomness)?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        self.open.insert(hash(&token), (agent.into(), expires_at));
        Ok(token)
    }

    /// Give the agent name the invitation was made for, once.
    pub fn redeem(
        &mut self,
        token: &str,
        now: OffsetDateTime,
    ) -> Result<String, InvitationError> {
        match self.open.remove(&hash(token)) {
            Some((agent, expires_at)) if now < expires_at => Ok(agent),
            _ => Err(InvitationError::Refused),
        }
    }
}

fn hash(token: &str) -> Vec<u8> {
    digest(&SHA256, token.as_bytes()).as_ref().to_vec()
}
