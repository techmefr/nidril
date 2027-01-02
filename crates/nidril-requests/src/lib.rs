//! What visitors ask of each application, counted from the journal that the web
//! server keeps for this: a date, an application, a status, a duration and a size.
//! Never an address, a page or a visitor.

pub mod portal;
pub mod speed;
pub mod standing;
pub mod visits;

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const SLOT: u64 = 300;
const HOUR: u64 = 3600;
const HOURS: u64 = 24;
/// An alert looks at the slots that touch this many seconds.
const RECENT: u64 = 600;
const MAX_LINE: u64 = 1024;
/// Each step of duration is a tenth longer than the one before.
const STEP: f64 = 1.1;
const LATE: f64 = 0.95;
/// A connection that stays open says nothing of how fast an answer is.
const SWITCHED: u16 = 101;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Count {
    requests: u64,
    /// Answers in 2xx, 3xx, 4xx and 5xx.
    answers: [u64; 4],
    bytes: u64,
    /// How many took each step of duration.
    durations: BTreeMap<u16, u64>,
}

fn step(milliseconds: f64) -> u16 {
    milliseconds.max(1.0).log(STEP).ceil() as u16
}

impl Count {
    fn take(&mut self, line: &Line) {
        self.requests += 1;
        self.bytes += line.bytes;
        let family = usize::from(line.status / 100).checked_sub(2);
        if let Some(answers) = family.and_then(|family| self.answers.get_mut(family)) {
            *answers += 1;
        }
        if line.status != SWITCHED {
            *self.durations.entry(step(line.milliseconds)).or_default() += 1;
        }
    }

    fn add(&mut self, other: &Self) {
        self.requests += other.requests;
        self.bytes += other.bytes;
        for (mine, theirs) in self.answers.iter_mut().zip(other.answers) {
            *mine += theirs;
        }
        for (step, count) in &other.durations {
            *self.durations.entry(*step).or_default() += count;
        }
    }

    fn errors(&self) -> u64 {
        self.answers[3]
    }

    /// The duration that 95 answers in 100 do not exceed, in milliseconds.
    fn late(&self) -> Option<u64> {
        reached(&self.durations, LATE).map(value)
    }
}

/// The step that this share of the values does not exceed.
fn reached(steps: &BTreeMap<u16, u64>, share: f64) -> Option<u16> {
    let total: u64 = steps.values().sum();
    let wanted = (total as f64 * share).ceil() as u64;
    let mut seen = 0;
    steps.iter().find_map(|(step, count)| {
        seen += count;
        (seen >= wanted).then_some(*step)
    })
}

fn value(step: u16) -> u64 {
    STEP.powi(i32::from(step)).round() as u64
}

struct Line<'a> {
    at: u64,
    application: &'a str,
    status: u16,
    milliseconds: f64,
    bytes: u64,
}

fn line(text: &str) -> Option<Line<'_>> {
    let words: Vec<&str> = text.split(' ').collect();
    let [at, application, status, seconds, bytes] = words.as_slice() else {
        return None;
    };
    let seconds: f64 = seconds.parse().ok()?;
    Some(Line {
        at: at.split('.').next()?.parse().ok()?,
        application,
        status: status.parse().ok()?,
        milliseconds: (seconds.is_finite() && seconds >= 0.0).then_some(seconds * 1000.0)?,
        bytes: bytes.parse().ok()?,
    })
}

/// Up to where a journal was read.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Place {
    #[serde(default)]
    file: u64,
    #[serde(default)]
    read: u64,
}

impl Place {
    /// Reads from where it stopped. A line still being written is left for later.
    fn follow(&mut self, file: File, take: &mut impl FnMut(&str)) -> io::Result<()> {
        let mut reader = BufReader::new(file);
        reader.seek(SeekFrom::Start(self.read))?;
        let mut text = Vec::new();
        loop {
            text.clear();
            let length = reader
                .by_ref()
                .take(MAX_LINE)
                .read_until(b'\n', &mut text)?;
            if length == 0 || (!text.ends_with(b"\n") && (length as u64) < MAX_LINE) {
                return Ok(());
            }
            self.read += length as u64;
            if let Ok(text) = std::str::from_utf8(&text) {
                take(text.trim_end());
            }
        }
    }

    /// The journal is changed for a new one from time to time: the end of the one
    /// before is read first.
    fn read(&mut self, journal: &Path, mut take: impl FnMut(&str)) -> io::Result<()> {
        let mut before = journal.as_os_str().to_owned();
        before.push(".1");
        for path in [PathBuf::from(before), journal.to_path_buf()] {
            let file = match File::open(&path) {
                Ok(file) => file,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            let about = file.metadata()?;
            let is_followed = about.ino() == self.file;
            if !is_followed && path != journal {
                continue;
            }
            if !is_followed || about.len() < self.read {
                self.file = about.ino();
                self.read = 0;
            }
            self.follow(file, &mut take)?;
        }
        Ok(())
    }
}

/// What was counted, and up to where the journal was read.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Counts {
    #[serde(default)]
    since: Option<u64>,
    #[serde(flatten)]
    place: Place,
    #[serde(default)]
    slots: BTreeMap<String, BTreeMap<u64, Count>>,
}

impl Counts {
    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    pub fn read(&mut self, journal: &Path, names: &[&str], now: u64) -> io::Result<()> {
        let oldest = (now / HOUR + 1).saturating_sub(HOURS) * HOUR;
        self.since.get_or_insert(now);
        self.slots.retain(|name, _| names.contains(&name.as_str()));
        for name in names {
            let slots = self.slots.entry((*name).into()).or_default();
            slots.retain(|at, _| *at >= oldest);
        }
        let slots = &mut self.slots;
        self.place.read(journal, |text| {
            let Some(line) = line(text).filter(|line| (oldest..=now + SLOT).contains(&line.at))
            else {
                return;
            };
            if let Some(slots) = slots.get_mut(line.application) {
                slots.entry(line.at / SLOT * SLOT).or_default().take(&line);
            }
        })
    }

    fn sum(slots: &BTreeMap<u64, Count>, from: u64, to: u64) -> Count {
        let mut sum = Count::default();
        slots.range(from..to).for_each(|(_, count)| sum.add(count));
        sum
    }

    /// For each application: lately, over the day, then hour by hour up to this one.
    pub fn report(&self, now: u64) -> String {
        let first = (now / HOUR + 1).saturating_sub(HOURS) * HOUR;
        let mut lines = vec![
            format!("at={now}"),
            format!("since={}", self.since.unwrap_or(now).max(first)),
        ];
        for (name, slots) in &self.slots {
            let recent = Self::sum(slots, now.saturating_sub(RECENT) / SLOT * SLOT, u64::MAX);
            lines.push(format!(
                "recent {name} {} {}",
                recent.requests,
                recent.errors()
            ));
            let day = Self::sum(slots, first, u64::MAX);
            let [good, moved, refused, failed] = day.answers;
            let late = day.late().map_or("-".into(), |late| late.to_string());
            lines.push(format!(
                "day {name} {} {good} {moved} {refused} {failed} {} {late}",
                day.requests, day.bytes
            ));
            let hours: Vec<Count> = (0..HOURS)
                .map(|hour| first + hour * HOUR)
                .map(|from| Self::sum(slots, from, from + HOUR))
                .collect();
            let row = |value: fn(&Count) -> u64| {
                let values: Vec<String> = hours.iter().map(|one| value(one).to_string()).collect();
                values.join(",")
            };
            lines.push(format!("hours {name} {}", row(|one| one.requests)));
            lines.push(format!("errors {name} {}", row(Count::errors)));
        }
        lines.join("\n") + "\n"
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        replace(path, &serde_json::to_vec(self)?)
    }
}

pub fn replace(path: &Path, content: &[u8]) -> io::Result<()> {
    let next = path.with_extension("next");
    fs::write(&next, content)?;
    fs::rename(next, path)
}
