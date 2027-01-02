//! Importing variables is all or nothing; exporting hides values unless asked.

use std::collections::BTreeMap;

/// What frameworks write into the pages they build, for anyone to read.
const PUBLIC_STARTS: [&str; 8] = [
    "PUBLIC_",
    "NEXT_PUBLIC_",
    "NUXT_PUBLIC_",
    "VITE_",
    "REACT_APP_",
    "VUE_APP_",
    "GATSBY_",
    "EXPO_PUBLIC_",
];

/// Whether the name itself says that the value is for everyone.
pub fn is_public(name: &str) -> bool {
    PUBLIC_STARTS.iter().any(|start| name.starts_with(start))
}

const SECRET_WORDS: [&str; 7] = [
    "SECRET", "SERVICE", "PRIVATE", "PASSWORD", "ADMIN", "MASTER", "ROOT",
];
/// How secret keys start at those who tell them apart.
const SECRET_STARTS: [&str; 3] = ["sb_secret_", "sk_", "rk_"];

/// Whether the name itself says that the value is for nobody else.
pub fn says_secret(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    SECRET_WORDS.iter().any(|word| name.contains(word))
}

/// Whether a value shows that it is a key with every right.
pub fn is_secret_key(value: &str) -> bool {
    SECRET_STARTS.iter().any(|start| value.starts_with(start))
}

/// The line that cannot be read, and nothing imported.
pub fn import(into: &mut BTreeMap<String, String>, text: &str) -> Result<usize, usize> {
    let mut read = BTreeMap::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, value) = line.split_once('=').ok_or(number + 1)?;
        let named = !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !named || read.insert(name.to_string(), value.to_string()).is_some() {
            return Err(number + 1);
        }
    }
    let count = read.len();
    into.extend(read);
    Ok(count)
}

pub fn export(variables: &BTreeMap<String, String>, reveal: bool) -> String {
    variables
        .iter()
        .map(|(name, value)| {
            let shown = if reveal { value.as_str() } else { "********" };
            format!("{name}={shown}\n")
        })
        .collect()
}
