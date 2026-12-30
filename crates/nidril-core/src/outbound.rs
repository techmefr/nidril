//! What leaves the platform, and what a plan may change.

/// A notification that fails is recorded; the deployment is not undone.
pub fn deploy_outcome(deployed: bool, notified: bool) -> (bool, Option<&'static str>) {
    let note = (deployed && !notified).then_some("the endpoint was not reached");
    (deployed, note)
}

/// The receiver's side: the signature must be the one computed there.
pub fn signature_matches(expected: &str, received: &str) -> bool {
    expected.len() == received.len()
        && !expected.is_empty()
        && expected
            .bytes()
            .zip(received.bytes())
            .fold(0u8, |all, (a, b)| all | (a ^ b))
            == 0
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Apply {
    Change(Vec<String>),
    /// Someone else changed what the plan was made from.
    Drifted,
}

/// Planning reads only: it takes the state by shared reference.
pub fn plan(current: &[String], wanted: &[String]) -> Vec<String> {
    let added = wanted.iter().filter(|w| !current.contains(w));
    let removed = current.iter().filter(|c| !wanted.contains(c));
    added
        .map(|w| format!("+{w}"))
        .chain(removed.map(|c| format!("-{c}")))
        .collect()
}

pub fn apply(planned_from: &[String], now: &[String], wanted: &[String]) -> Apply {
    if planned_from != now {
        Apply::Drifted
    } else {
        Apply::Change(plan(now, wanted))
    }
}

/// What may be sent to a model: nothing unless switched on and allowed.
pub fn to_model(enabled: bool, allowed: bool, text: &str, secrets: &[&str]) -> Option<String> {
    (enabled && allowed).then(|| {
        secrets
            .iter()
            .filter(|s| !s.is_empty())
            .fold(text.to_string(), |t, s| t.replace(s, "[hidden]"))
    })
}
