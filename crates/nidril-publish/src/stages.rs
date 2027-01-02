//! A release shown to a growing share of the visitors. It runs beside the live
//! one, which is not touched: giving up is only closing the way to it.

use crate::{
    build, check,
    config::{Config, Stages},
    events::Event,
    pipeline::{field, Publisher},
    pushed::is_label,
    Outcome,
};
use nidril_core::{job::JobState, Revision};
use nidril_store::{Job, Store};
use std::{
    fs,
    io::{ErrorKind, Read, Seek, SeekFrom},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Everyone.
const WHOLE: u8 = 100;
/// What is being answered when the way is closed has this long to end.
const GRACE: Duration = Duration::from_secs(2);
const MAX_TAIL: u64 = 4 * 1024 * 1024;
/// Errors, in hundredths of the requests, a release may make beyond the live one
/// and still go further by itself.
const TOLERATED: f64 = 1.0;
const MAX_ASKED: u64 = 1024;
const UPGRADED: &str = "101";

struct Rollout {
    release: Revision,
    /// What its publication will say of it once it is the live one.
    report: String,
}

/// What the visitors of one version got since the share last changed.
#[derive(Debug, Default, PartialEq)]
struct Measure {
    errors: usize,
    /// In milliseconds, sorted.
    delays: Vec<u64>,
    requests: usize,
}

impl Measure {
    fn part(&self) -> f64 {
        match self.requests {
            0 => 0.0,
            requests => 100.0 * self.errors as f64 / requests as f64,
        }
    }

    fn delay(&self, hundredth: usize) -> u64 {
        let last = self.delays.len().saturating_sub(1);
        let at = (self.delays.len() * hundredth / 100).min(last);
        self.delays.get(at).copied().unwrap_or_default()
    }

    fn told(&self) -> String {
        format!(
            "{},{},{},{}",
            self.requests,
            self.errors,
            self.delay(50),
            self.delay(95)
        )
    }
}

impl Stages {
    fn beside(&self) -> PathBuf {
        self.root.join("next")
    }

    /// Holds one file for each part of the visitors sent to the new release. The
    /// web server looks there for each request.
    fn open(&self) -> PathBuf {
        self.root.join("open")
    }

    fn record(&self) -> PathBuf {
        self.root.join("rollout")
    }

    fn command(&self, verb: &str) -> Vec<String> {
        self.run.iter().cloned().chain([verb.into()]).collect()
    }

    fn rollout(&self) -> Option<Rollout> {
        let report = fs::read_to_string(self.record()).ok()?;
        let release = field(&report, "release=")?;
        Some(Rollout { release, report })
    }

    fn share(&self) -> u8 {
        let Ok(entries) = fs::read_dir(self.open()) else {
            return 0;
        };
        entries
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
            .max()
            .unwrap_or_default()
    }

    fn after(&self, share: u8) -> u8 {
        self.steps
            .iter()
            .copied()
            .find(|step| *step > share)
            .unwrap_or(WHOLE)
    }

    /// Send the visitors of every step up to this one to the new release.
    fn raise(&self, share: u8) -> Outcome<()> {
        let steps = self.steps.iter().filter(|step| **step <= share);
        if self.open().is_dir() {
            for step in steps {
                let flag = self.open().join(step.to_string());
                // The age of a flag is that of its step.
                if !flag.exists() {
                    fs::write(flag, "")?;
                }
            }
            return Ok(());
        }
        let draft = self.root.join("opening");
        clear(&draft)?;
        fs::create_dir(&draft)?;
        for step in steps {
            fs::write(draft.join(step.to_string()), "")?;
        }
        Ok(fs::rename(draft, self.open())?)
    }

    /// Everyone goes back to the live release, at once.
    fn shut(&self) -> Outcome<bool> {
        let shut = self.root.join("shut");
        clear(&shut)?;
        match fs::rename(self.open(), &shut) {
            Ok(()) => clear(&shut).map(|()| true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    fn since(&self) -> Option<SystemTime> {
        fs::metadata(self.open().join(self.share().to_string()))
            .and_then(|flag| flag.modified())
            .ok()
    }

    /// The live release, then the new one.
    fn measures(&self) -> Outcome<(Measure, Measure)> {
        let since = self.since().map_or(0, seconds);
        let mut file = match fs::File::open(&self.log) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Default::default()),
            Err(e) => return Err(e.into()),
        };
        let length = file.metadata()?.len();
        file.seek(SeekFrom::Start(length.saturating_sub(MAX_TAIL)))?;
        let mut text = Vec::new();
        file.take(MAX_TAIL).read_to_end(&mut text)?;
        Ok(compare(&String::from_utf8_lossy(&text), since))
    }
}

/// Lines of `time side status delay`, as the web server writes them.
fn compare(log: &str, since: u64) -> (Measure, Measure) {
    let (mut live, mut next) = (Measure::default(), Measure::default());
    for line in log.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [time, side, status, .., delay] = words.as_slice() else {
            continue;
        };
        let is_recent = time
            .split('.')
            .next()
            .and_then(|time| time.parse::<u64>().ok())
            .is_some_and(|time| time >= since);
        // A connection kept open says nothing of how long an answer takes.
        if !is_recent || *status == UPGRADED {
            continue;
        }
        let measure = match *side {
            "live" => &mut live,
            "next" => &mut next,
            _ => continue,
        };
        measure.requests += 1;
        measure.errors += usize::from(status.starts_with('5'));
        if let Ok(delay) = delay.parse::<f64>() {
            measure.delays.push((delay * 1000.0).round() as u64);
        }
    }
    live.delays.sort_unstable();
    next.delays.sort_unstable();
    (live, next)
}

pub(crate) fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

pub(crate) fn clear(directory: &Path) -> Outcome<()> {
    match fs::remove_dir_all(directory) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Replace a file others read.
pub(crate) fn put(file: &Path, text: &str) -> Outcome<()> {
    let draft = file.with_extension("draft");
    fs::write(&draft, text)?;
    Ok(fs::rename(draft, file)?)
}

/// The same application, run a second time.
pub(crate) fn copy(
    config: &Config,
    root: PathBuf,
    restart: Vec<String>,
    check: SocketAddr,
) -> Config {
    Config {
        root,
        restart,
        check,
        liveness: Vec::new(),
        previews: None,
        stages: None,
        pages: None,
        copies: None,
        ..config.clone()
    }
}

impl Config {
    /// The same application, where the release under way runs.
    fn staged(&self, stages: &Stages) -> Self {
        copy(self, stages.beside(), stages.command("start"), stages.check)
    }
}

impl Publisher {
    fn stages(&self) -> Outcome<&Stages> {
        let stages = self.config.stages.as_ref();
        stages.ok_or_else(|| "releases are not rolled out by steps".into())
    }

    fn beside(&self, stages: &Stages) -> Self {
        Self {
            config: self.config.staged(stages),
            secrets: self.secrets.clone(),
        }
    }

    fn live_release(&self) -> Outcome<Option<Revision>> {
        Ok(nidril_static::status(&self.config.root)?.current)
    }

    /// Only a release that takes the place of another is rolled out.
    pub(crate) fn is_staged(&self, release: &Revision) -> Outcome<bool> {
        let replaces = |live: Revision| live != *release;
        Ok(self.config.stages.is_some() && self.live_release()?.is_some_and(replaces))
    }

    /// The commit visitors are being moved to.
    pub(crate) fn staged_commit(&self) -> Option<Revision> {
        let stages = self.config.stages.as_ref()?;
        let rollout = stages.rollout().filter(|_| stages.share() > 0)?;
        field(&rollout.report, "commit=")
    }

    pub(crate) fn is_rolled_out(&self, report: &str) -> bool {
        let Some(stages) = &self.config.stages else {
            return false;
        };
        let staged = field(report, "staged_release=");
        staged.is_some()
            && stages.share() > 0
            && stages.rollout().map(|rollout| rollout.release) == staged
    }

    /// Run a release beside the live one, and send it its first visitors.
    pub(crate) fn roll_out(
        &self,
        store: &mut Store,
        job: &Job,
        artifact: &Path,
        release: &Revision,
        report: &str,
    ) -> Outcome<String> {
        let stages = self.stages()?;
        // Nothing of it is live yet, which recovery reads.
        let staged = report
            .lines()
            .map(|line| match line.split_once('=') {
                Some(("release" | "commit", _)) => format!("staged_{line}"),
                _ => line.into(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        store.set_output(job.id, &staged)?;
        self.call_off(stages)?;
        fs::create_dir(stages.beside())?;
        let started = self.beside(stages).activate(artifact, release);
        // Another release may have answered there, and left its pages.
        if let Err(e) = started.and_then(|()| self.renew_copies()) {
            self.call_off(stages)?;
            return Err(format!("{e}; nobody was sent to it").into());
        }
        put(&stages.record(), report)?;
        let first = stages.after(0);
        stages.raise(first)?;
        Ok(format!("{staged}\nshare={first}"))
    }

    /// The rollout of this release, if it is still where the asker saw it.
    fn under_way(&self, release: &Revision) -> Outcome<(&Stages, Rollout)> {
        let stages = self.stages()?;
        let rollout = stages.rollout();
        let rollout = rollout.filter(|rollout| rollout.release == *release);
        Ok((
            stages,
            rollout.ok_or("this release is not being rolled out")?,
        ))
    }

    pub(crate) fn advance(
        &self,
        store: &mut Store,
        job: &Job,
        release: &Revision,
        from: u8,
    ) -> Outcome<String> {
        let (stages, rollout) = self.under_way(release)?;
        if stages.share() != from {
            return Err(format!("its share is no longer {from}").into());
        }
        let beside = self.beside(stages);
        if check::failing(&beside.config, &beside.config.readiness).is_some() {
            return Err(format!("the release does not answer: its share stays {from}").into());
        }
        let share = stages.after(from);
        if share < WHOLE {
            stages.raise(share)?;
            return Ok(format!("staged_release={release}\nshare={share}"));
        }
        // Everyone is on the copy beside while the application restarts.
        stages.raise(WHOLE)?;
        store.set_output(job.id, &rollout.report)?;
        let artifact = stages.beside().join("releases").join(release.as_str());
        if let Err(e) = self.activate(&artifact, release) {
            self.call_off(stages)?;
            return Err(format!("{e}; its rollout is over").into());
        }
        if let Err(e) = self.call_off(stages) {
            eprintln!("the copy beside was not removed: {e}");
        }
        Ok(self.follow(job.id, format!("{}\nshare={WHOLE}", rollout.report)))
    }

    pub(crate) fn abandon(&self, release: &Revision) -> Outcome<String> {
        let (stages, _) = self.under_way(release)?;
        self.call_off(stages)?;
        let live = self.live_release()?.ok_or("no live release")?;
        if check::failing(&self.config, &self.config.readiness).is_some() {
            return Err(format!("everyone is back on {live}, which does NOT answer").into());
        }
        Ok(format!("abandoned={release}\neveryone is back on {live}"))
    }

    /// Close the way to the copy beside, then stop and remove it.
    fn call_off(&self, stages: &Stages) -> Outcome<()> {
        if stages.shut()? {
            thread::sleep(GRACE);
        }
        let words = stages.command("stop");
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).stdin(Stdio::null());
        let limit = Duration::from_secs(self.config.start_seconds.max(1));
        match build::bounded(&mut command, limit) {
            Ok(Some(status)) if status.success() => {}
            _ => return Err("the copy beside was not stopped".into()),
        }
        clear(&stages.beside())?;
        match fs::remove_file(stages.record()) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// Remove what a crash left of a rollout nobody is on, or one that is over.
    pub fn settle(&self) -> Outcome<()> {
        let Some(stages) = &self.config.stages else {
            return Ok(());
        };
        let rollout = stages.rollout();
        if rollout.is_none() && !stages.beside().exists() && !stages.open().exists() {
            return Ok(());
        }
        let is_under_way = rollout.is_some_and(|rollout| {
            stages.share() > 0
                && self
                    .live_release()
                    .is_ok_and(|live| live.as_ref() != Some(&rollout.release))
        });
        match is_under_way {
            true => Ok(()),
            false => self.call_off(stages),
        }
    }

    /// Why a rollout does not go further by itself.
    fn held(&self, stages: &Stages, live: &Measure, next: &Measure) -> Option<&'static str> {
        let beside = self.beside(stages);
        if check::failing(&beside.config, &beside.config.readiness).is_some() {
            return Some("silent");
        }
        (next.part() > live.part() + TOLERATED).then_some("errors")
    }

    /// Go to the next step once the delay has passed, unless something is wrong.
    pub fn progress(&self) -> Outcome<()> {
        let Some(stages) = &self.config.stages else {
            return Ok(());
        };
        let (Some(rollout), Some(minutes), Some(since)) =
            (stages.rollout(), stages.minutes, stages.since())
        else {
            return Ok(());
        };
        if self.frozen()?.is_some() {
            return Ok(());
        }
        let delay = Duration::from_secs(minutes * 60);
        if !since.elapsed().is_ok_and(|age| age >= delay) {
            return Ok(());
        }
        let (live, next) = stages.measures()?;
        if self.held(stages, &live, &next).is_some() {
            return Ok(());
        }
        let event = Event::Advance {
            release: rollout.release,
            from: stages.share(),
        };
        self.accept_by(&event, "delay").map(|_| ())
    }

    /// Ask for a step or the end of a rollout. An order that failed is given again.
    pub fn order(&self, event: &Event, initiator: &str) -> Outcome<i64> {
        let (Event::Advance { release, .. } | Event::Abandon(release)) = event else {
            return Err("not an order about a rollout".into());
        };
        if let Some(freeze) = self.freeze_on(event)? {
            return Err(freeze.refusal().into());
        }
        let (stages, _) = self.under_way(release)?;
        if let Event::Advance { from, .. } = event {
            if stages.share() != *from {
                return Err(format!("its share is no longer {from}").into());
            }
        }
        // Once everyone is there, the live one may be restarting: it waits its turn.
        let is_shut = matches!(event, Event::Abandon(_)) && stages.share() < WHOLE;
        let (mut id, _) = self.accept_by(event, initiator)?;
        // A build may be running: the visitors do not wait for it to end.
        if is_shut {
            stages.shut()?;
        }
        while self.job(id)?.0 == JobState::Failed {
            id = self.retry(id)?;
        }
        Ok(id)
    }

    pub(crate) fn desk(&self) -> Option<&PathBuf> {
        let stages = self.config.stages.as_ref().map(|stages| &stages.desk);
        let pages = self.config.pages.as_ref().map(|pages| &pages.desk);
        let copies = self.config.copies.as_ref().map(|copies| &copies.desk);
        stages.or(pages).or(copies).or(self.config.desk.as_ref())
    }

    /// Answer what the console asks, and say where the rollout is.
    pub fn attend(&self) -> Outcome<()> {
        let Some(desk) = self.desk() else {
            return Ok(());
        };
        for entry in fs::read_dir(desk.join("inbox"))? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str().filter(|name| is_request(name)) else {
                continue;
            };
            let said = match self.obey(&entry.path()) {
                Ok(done) => format!("ok\n{done}\n"),
                Err(e) => format!("failed\n{e}\n"),
            };
            fs::remove_file(entry.path())?;
            put(&desk.join("done").join(name), &said)?;
        }
        Ok(())
    }

    fn obey(&self, request: &Path) -> Outcome<String> {
        if !fs::symlink_metadata(request)?.is_file() {
            return Err("not a request".into());
        }
        let mut text = String::new();
        fs::File::open(request)?
            .take(MAX_ASKED)
            .read_to_string(&mut text)?;
        let words: Vec<&str> = text.split_whitespace().collect();
        let event = match words.as_slice() {
            ["advance", _, release, from] => Event::Advance {
                release: release.parse()?,
                from: from.parse()?,
            },
            ["abandon", _, release] => Event::Abandon(release.parse()?),
            ["drop", _, release] => {
                self.drop_pages(&release.parse()?)?;
                return Ok("its pages go to the live release".into());
            }
            ["refresh", _, path] => {
                self.ask_copies(&[path.to_string()])?;
                return Ok("asked".into());
            }
            ["halt", _, id] => {
                let is_over = self.halt(id.parse()?)? == JobState::Cancelled;
                let said = if is_over {
                    "taken out of the queue"
                } else {
                    "asked to stop"
                };
                return Ok(said.into());
            }
            ["freeze", _, hours, reason @ ..] => {
                self.freeze(hours.parse()?, &reason.join(" "))?;
                return Ok("nothing new goes live".into());
            }
            ["promote", _, preview, commit, sealed] => {
                let (commit, sealed) = (commit.parse()?, sealed.parse()?);
                let id = self.order_adoption(preview, &commit, &sealed, "console")?;
                return Ok(format!("asked, job {id}"));
            }
            ["publish", _] => {
                let seed = format!("console-{}", seconds(SystemTime::now()));
                let (id, _) = self.accept_by(&Event::Content(seed), "console")?;
                return Ok(format!("asked, job {id}"));
            }
            ["pushed", _, who, branch, after] if is_label(who) => {
                return self.take_push(who, branch, after.parse()?);
            }
            ["thaw", _] => {
                self.thaw()?;
                return Ok("publications go live again".into());
            }
            ["rebuild", _, id] => {
                let id = id.parse()?;
                if !Self::is_build(&self.store()?.job(id)?) {
                    return Err("this is not a publication".into());
                }
                return Ok(format!("asked, job {}", self.retry(id)?));
            }
            _ => return Err("not a request".into()),
        };
        let id = self.order(&event, "console")?;
        Ok(format!("asked, job {id}"))
    }

    /// Where the rollout is, in one line.
    pub fn rollout(&self) -> Outcome<String> {
        let stages = self.stages()?;
        let steps: Vec<String> = stages.steps.iter().map(u8::to_string).collect();
        let minutes = stages
            .minutes
            .map_or("none".into(), |minutes| minutes.to_string());
        let plan = format!(
            "steps={} minutes={minutes} at={}",
            steps.join(","),
            seconds(SystemTime::now())
        );
        let share = stages.share();
        let Some(rollout) = stages.rollout().filter(|_| share > 0) else {
            return Ok(format!("state=idle {plan}"));
        };
        let (live, next) = stages.measures()?;
        Ok(format!(
            "state=open release={} previous={} share={share} then={} since={} held={} live={} next={} {plan}",
            rollout.release,
            self.live_release()?
                .map_or("none".into(), |live| live.to_string()),
            stages.after(share),
            stages.since().map_or(0, seconds),
            self.held(stages, &live, &next).unwrap_or("none"),
            live.told(),
            next.told(),
        ))
    }

    /// Leave that line where the console reads it, and forget old answers.
    pub fn tell(&self) -> Outcome<()> {
        const KEPT: Duration = Duration::from_secs(3600);
        let Some(desk) = self.desk() else {
            return Ok(());
        };
        if self.config.stages.is_some() {
            put(&desk.join("status"), &format!("{}\n", self.rollout()?))?;
        }
        self.tell_previews(desk)?;
        self.tell_pages()?;
        self.tell_copies()?;
        for entry in fs::read_dir(desk.join("done"))? {
            let entry = entry?;
            let age = entry.metadata()?.modified()?.elapsed();
            if age.is_ok_and(|age| age > KEPT) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
}

fn is_request(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_versions_are_compared_since_the_last_step() {
        let log = "99.5 next 500 9.000\n100.1 live 200 0.010\n100.2 live 200 0.030\n\
                   101.0 next 502 0.001, 0.200\n101.1 next 200 0.020\n101.2 next 101 60.000\n\
                   102.0 next 504 -\nbroken\n103.0 other 200 1.0\n";
        let (live, next) = compare(log, 100);
        assert_eq!(live.told(), "2,0,30,30");
        assert_eq!(next.told(), "3,2,200,200");
        assert!(next.part() > live.part() + TOLERATED);
        assert_eq!(Measure::default().told(), "0,0,0,0");
    }

    #[test]
    fn a_request_has_a_plain_name() {
        assert!(is_request("1700000000-3"));
        assert!(!is_request("../status") && !is_request("") && !is_request(".hidden"));
    }
}
