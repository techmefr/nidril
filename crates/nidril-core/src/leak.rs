//! Secret values must not reach anything that is kept or shown.

const HIDDEN: &str = "[hidden]";

/// Holds the values only to remove them.
pub struct Redactor {
    values: Vec<String>,
}

impl Redactor {
    /// Longest first, so that a value containing another goes entirely.
    pub fn new<I: IntoIterator<Item = String>>(values: I) -> Self {
        let mut values: Vec<String> = values.into_iter().filter(|v| !v.is_empty()).collect();
        values.sort_by_key(|v| std::cmp::Reverse(v.len()));
        Self { values }
    }

    pub fn clean(&self, text: &str) -> String {
        self.values
            .iter()
            .fold(text.to_string(), |text, value| text.replace(value, HIDDEN))
    }

    /// The names of the surfaces where a value shows.
    pub fn leaks<'a>(&self, surfaces: &[(&'a str, &str)]) -> Vec<&'a str> {
        surfaces
            .iter()
            .filter(|(_, text)| self.values.iter().any(|value| text.contains(value)))
            .map(|(name, _)| *name)
            .collect()
    }
}

/// An artefact goes forward only if nothing leaks and its checks passed.
pub fn may_promote(redactor: &Redactor, surfaces: &[(&str, &str)], checks_passed: bool) -> bool {
    checks_passed && redactor.leaks(surfaces).is_empty()
}
