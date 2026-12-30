//! Whether a session may act, and when it must prove itself again.

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Session {
    pub principal: String,
    pub expires_at: u64,
    pub authenticated_at: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Denied {
    /// No session, or an expired one.
    Unauthenticated,
    /// The action destroys something and the proof of identity is too old.
    Reauthenticate,
}

impl Denied {
    pub fn status(self) -> u16 {
        match self {
            Self::Unauthenticated => 401,
            Self::Reauthenticate => 403,
        }
    }
}

/// `fresh_for` is how long an authentication counts for destructive actions.
pub fn check(
    session: Option<&Session>,
    destructive: bool,
    fresh_for: u64,
    now: u64,
) -> Result<&Session, Denied> {
    let session = session
        .filter(|s| now < s.expires_at)
        .ok_or(Denied::Unauthenticated)?;
    if destructive && now.saturating_sub(session.authenticated_at) >= fresh_for {
        return Err(Denied::Reauthenticate);
    }
    Ok(session)
}
