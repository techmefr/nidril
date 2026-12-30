//! The read-only JSON the web view is built from. Every string written is a
//! checked name, a fixed action or a validated revision: nothing needs escaping.

use nidril_static::{history, status};
use std::{
    error::Error,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn quoted<T: std::fmt::Display>(value: Option<T>) -> String {
    value.map_or_else(|| "null".into(), |v| format!("\"{v}\""))
}

pub fn json(declarations: &[String]) -> Result<String, Box<dyn Error>> {
    let mut applications = Vec::new();
    for declaration in declarations {
        let (name, root) = declaration
            .split_once('=')
            .filter(|(name, _)| is_name(name))
            .ok_or("expected <name>=<deployment-root>, name in a-z, 0-9 and -")?;
        let live = status(Path::new(root))?;
        let events: Vec<String> = history(Path::new(root))?
            .iter()
            .map(|e| {
                format!(
                    "{{\"at\":{},\"action\":\"{}\",\"revision\":\"{}\"}}",
                    e.at, e.action, e.revision
                )
            })
            .collect();
        applications.push(format!(
            "{{\"name\":\"{name}\",\"current\":{},\"previous\":{},\"events\":[{}]}}",
            quoted(live.current),
            quoted(live.previous),
            events.join(",")
        ));
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    Ok(format!(
        "{{\"generatedAt\":{now},\"applications\":[{}]}}",
        applications.join(",")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_root_is_reported_and_a_hostile_name_refused() {
        let root = std::env::temp_dir().join(format!("nidril-report-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let text = json(&[format!("blog={}", root.display())]).unwrap();
        assert!(text.ends_with(
            "\"applications\":[{\"name\":\"blog\",\"current\":null,\"previous\":null,\"events\":[]}]}"
        ));
        assert!(json(&[format!("a\"b={}", root.display())]).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
