//! Groups, quotas, themes, releases and independence from outside services.

use std::collections::{BTreeMap, BTreeSet};

pub fn has_access(groups: &BTreeMap<String, BTreeSet<String>>, group: &str, user: &str) -> bool {
    groups
        .get(group)
        .is_some_and(|members| members.contains(user))
}

/// Over quota is reported; nothing is changed.
pub fn over_quota(used: &BTreeMap<String, u64>, quota: &BTreeMap<String, u64>) -> Vec<String> {
    used.iter()
        .filter(|(name, value)| quota.get(*name).is_some_and(|q| *value > q))
        .map(|(name, _)| name.clone())
        .collect()
}

fn luminance(rgb: [u8; 3]) -> f64 {
    let channel = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
}

/// WCAG contrast of text on its background.
pub fn contrast(text: [u8; 3], background: [u8; 3]) -> f64 {
    let (a, b) = (luminance(text), luminance(background));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// An audit export never leaves its organisation.
pub fn audit_of<'a>(rows: &[(&'a str, &'a str)], organisation: &str) -> Vec<&'a str> {
    rows.iter()
        .filter(|(org, _)| *org == organisation)
        .map(|(_, line)| *line)
        .collect()
}

/// One failed negative test on a frontier stops the release.
pub fn release_allowed(results: &BTreeMap<&str, bool>) -> bool {
    ["api", "agent", "build", "ui"]
        .iter()
        .all(|frontier| results.get(frontier) == Some(&true))
}

/// Local work needs nothing outside, except the sources that were asked for.
pub fn works_offline(needs: &[&str], required_sources: &[&str]) -> bool {
    needs.iter().all(|need| required_sources.contains(need))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Module {
    pub name: String,
    pub payment: bool,
    pub external_account: bool,
}

/// Nothing is switched on that would need money or an outside account.
pub fn default_modules(all: &[Module]) -> Vec<&str> {
    all.iter()
        .filter(|m| !m.payment && !m.external_account)
        .map(|m| m.name.as_str())
        .collect()
}
