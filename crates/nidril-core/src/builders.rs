//! Which agents may work, and what a builder is given and trusted with.

use crate::placement::{causes, Host, Needs};
use std::collections::BTreeMap;

/// Only a registered host that fits can be a target; an offline one never fits.
pub fn may_target(registered: &[&str], host: &Host, needs: &Needs) -> bool {
    registered.contains(&host.name.as_str()) && causes(host, needs).is_empty()
}

/// Only the credentials granted to this builder, whatever it asks for.
pub fn credentials<'a>(
    builder: &str,
    asked: &[&str],
    granted: &'a BTreeMap<String, Vec<String>>,
) -> Vec<&'a str> {
    granted.get(builder).map_or_else(Vec::new, |own| {
        own.iter()
            .map(String::as_str)
            .filter(|c| asked.contains(c))
            .collect()
    })
}

/// What a builder delivers counts only if it is what was expected.
pub fn accept(expected_digest: &str, delivered_digest: &str) -> bool {
    !expected_digest.is_empty() && expected_digest == delivered_digest
}
