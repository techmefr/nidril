//! Importing variables is all or nothing; exporting hides values unless asked.

use std::collections::BTreeMap;

/// The line that cannot be read, and nothing imported.
pub fn import(
    into: &mut BTreeMap<String, String>,
    text: &str,
) -> Result<usize, usize> {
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
