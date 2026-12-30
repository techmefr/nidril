//! A log that only grows, and work interrupted half way.

#[derive(Debug, Default)]
pub struct Log {
    entries: Vec<String>,
}

impl Log {
    pub fn append(&mut self, entry: &str) {
        self.entries.push(entry.into());
    }

    /// Read only: nothing gives a way to change or remove an entry.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Done,
    /// Interrupted: someone has to look before anything is tried again.
    Unknown,
}

pub fn outcome(finished: bool) -> Outcome {
    if finished {
        Outcome::Done
    } else {
        Outcome::Unknown
    }
}

/// Lines of output, saying when some were left out.
pub fn tail(lines: &[String], keep: usize) -> Vec<String> {
    let dropped = lines.len().saturating_sub(keep);
    let mut shown = Vec::new();
    if dropped > 0 {
        shown.push(format!("[{dropped} earlier lines not kept]"));
    }
    shown.extend_from_slice(&lines[dropped..]);
    shown
}
