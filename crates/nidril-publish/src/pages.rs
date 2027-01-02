//! A page already open keeps the release that served it. When another one takes
//! its place, the old one goes on beside, for a while, for the pages it served.
//! It also answers everyone while the application restarts.

use crate::{
    build, check,
    config::{Config, Pages},
    pipeline::Publisher,
    stages::{clear, copy, put, seconds},
    Outcome,
};
use nidril_core::Revision;
use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, SystemTime},
};

/// Pages are told apart by the turn of their release, which goes round.
const TURNS: u8 = 10;
/// Added to the turn while the old release answers everyone.
const ALL: &str = "-all";
/// What is being answered when the way is closed has this long to end.
const GRACE: Duration = Duration::from_secs(2);

impl Pages {
    fn past(&self) -> PathBuf {
        self.root.join("past")
    }

    /// Holds one file, named after the turn of the live release.
    fn turns(&self) -> PathBuf {
        self.root.join("turn")
    }

    /// Holds the turn of the release kept for its pages. The web server looks in
    /// both for each request.
    fn open(&self) -> PathBuf {
        self.root.join("open")
    }

    /// The turn of the live release, and whether the old one answers everyone.
    fn turn(&self) -> Outcome<Option<(u8, bool)>> {
        for entry in listed(&self.turns())? {
            let (turn, is_bridged) = match entry.strip_suffix(ALL) {
                Some(turn) => (turn, true),
                None => (entry.as_str(), false),
            };
            if let Some(turn) = turn.parse().ok().filter(|turn| *turn < TURNS) {
                return Ok(Some((turn, is_bridged)));
            }
        }
        Ok(None)
    }

    /// One rename: the web server never sees two turns.
    fn turn_to(&self, to: u8, is_bridged: bool) -> Outcome<()> {
        let name = |turn: u8, is_bridged| match is_bridged {
            true => format!("{turn}{ALL}"),
            false => turn.to_string(),
        };
        let wanted = self.turns().join(name(to, is_bridged));
        match self.turn()? {
            Some((turn, was)) => fs::rename(self.turns().join(name(turn, was)), wanted)?,
            None => {
                fs::create_dir_all(self.turns())?;
                fs::write(wanted, "")?;
            }
        }
        Ok(())
    }

    fn kept_since(&self) -> Option<SystemTime> {
        let turn = listed(&self.open()).ok()?.into_iter().next()?;
        fs::metadata(self.open().join(turn)).ok()?.modified().ok()
    }

    /// Its pages go to the live release, at once.
    fn shut(&self) -> Outcome<bool> {
        let turns = listed(&self.open())?;
        for turn in &turns {
            match fs::remove_file(self.open().join(turn)) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(!turns.is_empty())
    }

    fn release(&self) -> Option<Revision> {
        nidril_static::status(&self.past()).ok()?.current
    }

    fn command(&self, verb: &str) -> Vec<String> {
        self.run.iter().cloned().chain([verb.into()]).collect()
    }
}

fn listed(directory: &std::path::Path) -> Outcome<Vec<String>> {
    let entries = match fs::read_dir(directory) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut names = Vec::new();
    for entry in entries {
        names.extend(entry?.file_name().into_string());
    }
    Ok(names)
}

impl Config {
    fn past(&self, pages: &Pages) -> Self {
        copy(self, pages.past(), pages.command("start"), pages.check)
    }
}

impl Publisher {
    /// Put a release in the place of the live one, which goes on beside for its
    /// own pages.
    pub(crate) fn take_over(
        &self,
        release: &Revision,
        replace: impl FnOnce() -> Outcome<()>,
    ) -> Outcome<()> {
        let Some(pages) = &self.config.pages else {
            return replace();
        };
        let live = nidril_static::status(&self.config.root)?.current;
        let Some(live) = live.filter(|live| live != release) else {
            replace()?;
            if pages.turn()?.is_none() {
                pages.turn_to(0, false)?;
            }
            return Ok(());
        };
        let turn = pages.turn()?.map_or(0, |(turn, _)| turn);
        // A release is not held back because the old one cannot be kept.
        let is_held = match self.hold(pages, &live, turn) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("open pages are not kept on {live}: {e}");
                self.let_go(pages)?;
                false
            }
        };
        if let Err(e) = replace() {
            pages.turn_to(turn, false)?;
            self.let_go(pages)?;
            return Err(e);
        }
        if is_held {
            fs::create_dir_all(pages.open())?;
            fs::write(pages.open().join(turn.to_string()), "")?;
        }
        pages.turn_to((turn + 1) % TURNS, false)
    }

    /// Run the live release beside, and let it answer everyone.
    fn hold(&self, pages: &Pages, live: &Revision, turn: u8) -> Outcome<()> {
        self.let_go(pages)?;
        fs::create_dir_all(pages.past())?;
        let beside = Self {
            config: self.config.past(pages),
            secrets: self.secrets.clone(),
        };
        let artifact = self.config.root.join("releases").join(live.as_str());
        beside.activate(&artifact, live)?;
        // An older release answered there until now, and left its pages.
        self.renew_copies()?;
        pages.turn_to(turn, true)
    }

    /// Close the way to the old release, then stop and remove it.
    fn let_go(&self, pages: &Pages) -> Outcome<()> {
        if pages.shut()? {
            thread::sleep(GRACE);
        }
        if !pages.past().exists() {
            return Ok(());
        }
        let words = pages.command("stop");
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).stdin(Stdio::null());
        let limit = Duration::from_secs(self.config.start_seconds.max(1));
        match build::bounded(&mut command, limit) {
            Ok(Some(status)) if status.success() => clear(&pages.past()),
            _ => Err("the old release was not stopped".into()),
        }
    }

    /// Let the old release go once its time has passed, it was excluded, or a
    /// crash left it there. Only the thread that publishes may call this.
    pub fn tidy_pages(&self) -> Outcome<()> {
        let Some(pages) = &self.config.pages else {
            return Ok(());
        };
        let live = nidril_static::status(&self.config.root)?.current;
        let past = pages.release();
        let is_replaced = past.is_some() && live.is_some() && live != past;
        if let Some((turn, true)) = pages.turn()? {
            if is_replaced {
                fs::create_dir_all(pages.open())?;
                fs::write(pages.open().join(turn.to_string()), "")?;
                return pages.turn_to((turn + 1) % TURNS, false);
            }
            pages.turn_to(turn, false)?;
        }
        let life = Duration::from_secs(pages.minutes * 60);
        let is_young = pages
            .kept_since()
            .is_some_and(|since| since.elapsed().map_or(true, |age| age < life));
        match is_replaced && is_young {
            true => Ok(()),
            false => self.let_go(pages),
        }
    }

    /// Send the pages of this old release to the live one, at once.
    pub fn drop_pages(&self, release: &Revision) -> Outcome<()> {
        let pages = self.pages()?;
        if pages.kept_since().is_none() || pages.release().as_ref() != Some(release) {
            return Err("this release is not kept for its pages".into());
        }
        pages.shut()?;
        Ok(())
    }

    fn pages(&self) -> Outcome<&Pages> {
        let pages = self.config.pages.as_ref();
        pages.ok_or_else(|| "open pages are not kept on their release".into())
    }

    /// Which release is kept for its pages, in one line.
    pub fn kept(&self) -> Outcome<String> {
        let pages = self.pages()?;
        let plan = format!(
            "minutes={} at={}",
            pages.minutes,
            seconds(SystemTime::now())
        );
        let (Some(since), Some(release)) = (pages.kept_since(), pages.release()) else {
            return Ok(format!("state=idle {plan}"));
        };
        let past = self.config.past(pages);
        let health = match check::failing(&past, &past.readiness) {
            None => "good",
            Some(_) => "silent",
        };
        Ok(format!(
            "state=kept release={release} until={} health={health} {plan}",
            seconds(since) + pages.minutes * 60
        ))
    }

    pub(crate) fn tell_pages(&self) -> Outcome<()> {
        let Some(pages) = &self.config.pages else {
            return Ok(());
        };
        put(&pages.desk.join("pages"), &format!("{}\n", self.kept()?))
    }
}
