//! Variables of applications. The value comes sealed for the host: this program
//! passes it on and cannot read it.

use std::fmt;

/// A public key and a tag around at least nothing, and around the longest value.
const SEALED: std::ops::RangeInclusive<usize> = 108..=2840;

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
