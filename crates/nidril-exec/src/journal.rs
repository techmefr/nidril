//! The journal of a publication as its publisher leaves it, and what follows a
//! given line of it: enough to watch a build without reading it all each time.

/// With room for what comes before the lines: an answer holds 4 KiB.
const SLICE_BYTES: usize = 3400;
/// A longer line is cut once its secrets are masked, never before.
const MAX_LINE: usize = 300;
const MAX_STEPS: usize = 8;
const MAX_STEP: usize = 56;

pub(crate) struct Journal<'a> {
    state: &'a str,
    /// The number of its first line: a long journal only keeps its end.
    first: usize,
    steps: Vec<&'a str>,
    pub(crate) text: &'a str,
}

impl<'a> Journal<'a> {
    pub(crate) fn parse(file: &'a str) -> Self {
        Self::headed(file).unwrap_or(Self {
            state: "unknown",
            first: 0,
            steps: Vec::new(),
            text: file,
        })
    }

    fn headed(file: &'a str) -> Option<Self> {
        let (head, text) = file.strip_prefix("journal ")?.split_once("\n\n")?;
        let mut lines = head.lines();
        let (state, first) = lines.next()?.split_once(' ')?;
        Some(Self {
            state,
            first: first.parse().ok()?,
            steps: lines
                .filter_map(|line| line.strip_prefix("step "))
                .filter(|step| step.len() <= MAX_STEP)
                .take(MAX_STEPS)
                .collect(),
            text,
        })
    }

    /// The lines from number `from` that fit in an answer, and where to go on.
    /// Counted by lines: nobody can ask for the end of one, past the word that
    /// has the rest of it masked.
    pub(crate) fn after(&self, from: usize, masked: impl Fn(&str) -> String) -> String {
        let last = self.first + self.text.lines().count();
        let from = from.clamp(self.first, last);
        let mut shown = String::new();
        let mut next = from;
        for line in self.text.lines().skip(from - self.first) {
            let line = cut(&masked(line));
            if shown.len() + line.len() >= SLICE_BYTES {
                break;
            }
            shown += &line;
            shown.push('\n');
            next += 1;
        }
        let steps: String = self
            .steps
            .iter()
            .map(|step| format!("step={step}\n"))
            .collect();
        format!(
            "state={}\nfrom={from}\nnext={next}\nlast={last}\n{steps}\n{shown}",
            self.state
        )
    }
}

fn cut(line: &str) -> String {
    match line.char_indices().nth(MAX_LINE) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.into(),
    }
}
