//! What each application is made of, and which ones hold a given component.

use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
};

const MOST: usize = 60;
const MAX_LIST: u64 = 8 * 1024 * 1024;

/// One name, or the beginning of one: enough to tell two packages apart.
pub(crate) fn is_component(text: &str) -> bool {
    (2..=64).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/@+-".contains(&b))
}

/// The components whose name holds this text, in each list of the directory.
pub(crate) fn uses(text: &str, lists: &[String], directory: &Path) -> Result<String, String> {
    let wanted = text.to_ascii_lowercase();
    let (mut kept, mut total) = (Vec::new(), 0);
    for application in lists {
        let file = File::open(directory.join(application))
            .map_err(|e| format!("list unreadable: {}", e.kind()))?;
        for line in BufReader::new(file.take(MAX_LIST)).lines() {
            let line = line.map_err(|e| format!("list unreadable: {}", e.kind()))?;
            let name = line.split(' ').next().unwrap_or_default();
            if !name.to_ascii_lowercase().contains(&wanted) {
                continue;
            }
            total += 1;
            if kept.len() < MOST {
                kept.push(format!("{application} {line}"));
            }
        }
    }
    Ok(format!("total={total}\n{}", kept.join("\n")))
}
