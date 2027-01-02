//! A figure an application tells of itself: where it is asked, the way to it in
//! the answer, and the variable that holds the key it takes.

use serde_json::{json, Value};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Figure {
    pub path: String,
    pub field: String,
    /// The header, and the variable of the application it is filled with.
    pub key: Option<(String, String)>,
}

impl Figure {
    pub(crate) fn kept(&self) -> Value {
        let (header, variable) = self.key.clone().unzip();
        json!({ "path": self.path, "field": self.field, "header": header, "variable": variable })
    }

    pub(crate) fn read(kept: &Value) -> Option<Self> {
        let of = |key: &str| kept[key].as_str().map(String::from);
        Some(Self {
            path: of("path")?,
            field: of("field")?,
            key: of("header").zip(of("variable")),
        })
    }
}

impl fmt::Display for Figure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.path, self.field)?;
        match &self.key {
            Some((header, variable)) => write!(f, " {header} {variable}"),
            None => Ok(()),
        }
    }
}

pub(crate) fn is_field(text: &str) -> bool {
    let is_key = |key: &str| {
        !key.is_empty()
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    };
    text.len() <= 200 && text.split('.').all(is_key)
}

/// A header that carries a key, and does not change where the request goes.
pub(crate) fn is_plain_header(text: &str) -> bool {
    let is_taken = ["host", "content-length", "transfer-encoding", "connection"]
        .contains(&text.to_ascii_lowercase().as_str());
    !is_taken
        && text.len() <= 64
        && text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
