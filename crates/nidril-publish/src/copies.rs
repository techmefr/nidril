//! Copies of pages the web server keeps, and answers with. They belong to a
//! release: when it changes, none of them is used any more. Between two releases
//! a page is made again after a delay, or when it is asked for here.

use crate::{
    config::{Config, Copies},
    digest,
    pipeline::Publisher,
    stages::{put, seconds},
    Outcome,
};
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Read, Seek, SeekFrom, Write},
    net::TcpStream,
    os::unix::fs::symlink,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// An application has this long to make a page again.
const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_HEAD: usize = 64 * 1024;
const MAX_PAGE: u64 = 64 * 1024 * 1024;
const MAX_PATH: usize = 900;
/// Pages asked for in one call, and waiting at a time.
const MOST_ASKED: usize = 50;
const MOST_WAITING: usize = 1000;
/// What is read of the journal: its end.
const TAIL: u64 = 256 * 1024;
const HOUR: f64 = 3600.0;
/// Answers the web server keeps, the absence of a page included.
pub const KEPT: [u16; 7] = [200, 301, 302, 307, 308, 404, 410];

/// A page whose last try failed: the old one is still shown.
struct Failure {
    page: String,
    at: u64,
    status: String,
}

impl Copies {
    /// Names the copies in use: the web server resolves it for each request.
    fn link(&self) -> PathBuf {
        self.root.join("of")
    }

    fn epochs(&self) -> PathBuf {
        self.root.join("epochs")
    }

    fn queue(&self) -> PathBuf {
        self.root.join("queue")
    }

    /// Whether the copies of this page are kept.
    fn holds(&self, path: &str) -> bool {
        let page = path.split('?').next().unwrap_or_default();
        let is_plain = path.len() <= MAX_PATH
            && path.bytes().all(|b| b.is_ascii_graphic() && b != b'#')
            && !page.split('/').any(|part| part == ".." || part == ".");
        let is_under = |kept: &String| {
            let rest = page.strip_prefix(kept.as_str());
            rest.is_some_and(|rest| rest.is_empty() || (kept != "/" && rest.starts_with('/')))
        };
        is_plain && self.paths.iter().any(is_under)
    }

    /// Ask for a page through the web server, which keeps what it is given.
    fn make(&self, host: &str, path: &str) -> Outcome<()> {
        let mut stream = TcpStream::connect_timeout(&self.check, TIMEOUT)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let request = format!("GET {path} HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes())?;
        let mut reply = stream.take(MAX_PAGE);
        let mut start = Vec::new();
        (&mut reply).take(MAX_HEAD as u64).read_to_end(&mut start)?;
        // Read to its end: a page left half way is not kept.
        std::io::copy(&mut reply, &mut std::io::sink())?;
        let start = String::from_utf8_lossy(&start).to_ascii_lowercase();
        let (head, _) = start.split_once("\r\n\r\n").ok_or("no answer")?;
        let status: u16 = head
            .split_whitespace()
            .nth(1)
            .and_then(|word| word.parse().ok())
            .ok_or("no answer")?;
        if !KEPT.contains(&status) {
            return Err(format!("the application answered {status}: the old page stays").into());
        }
        let is_personal = head.lines().any(|line| {
            let refuses = ["private", "no-store", "no-cache"];
            line.starts_with("set-cookie:")
                || (line.starts_with("cache-control:")
                    && refuses.iter().any(|word| line.contains(word)))
        });
        match is_personal {
            true => Err("the application asks that this page not be kept".into()),
            false => Ok(()),
        }
    }

    /// How many pages were made in the last hour, and those whose last try failed.
    fn journal(&self) -> Outcome<(usize, Vec<Failure>)> {
        let mut file = match fs::File::open(&self.log) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok((0, Vec::new())),
            file => file?,
        };
        let size = file.metadata()?.len();
        file.seek(SeekFrom::Start(size.saturating_sub(TAIL)))?;
        let mut text = Vec::new();
        file.take(TAIL).read_to_end(&mut text)?;
        let text = String::from_utf8_lossy(&text);
        let since = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs_f64() - HOUR;
        let mut made = 0;
        let mut last = BTreeMap::new();
        // A first line cut short is left out.
        let skipped = usize::from(size > TAIL);
        for line in text.lines().skip(skipped) {
            let mut words = line.split(' ');
            let (Some(at), Some(path)) = (words.next(), words.next_back()) else {
                continue;
            };
            // Several tries are told "502, 200": the last one counts.
            let status = words.next_back().unwrap_or_default();
            // Nobody was asked: the line says nothing.
            if status == "-" {
                continue;
            }
            let Some(at) = at.parse().ok().filter(|at: &f64| *at > since) else {
                continue;
            };
            let is_made = status.parse().is_ok_and(|status| KEPT.contains(&status));
            made += usize::from(is_made);
            let page = path.split('?').next().unwrap_or_default();
            if self.holds(page) {
                last.insert(page.to_string(), (is_made, at as u64, status.to_string()));
            }
        }
        let mut failing: Vec<_> = last
            .into_iter()
            .filter(|(_, (is_made, _, _))| !is_made)
            .map(|(page, (_, at, status))| Failure { page, at, status })
            .collect();
        failing.sort_by_key(|failure| std::cmp::Reverse(failure.at));
        Ok((made, failing))
    }
}

impl Publisher {
    fn copies(&self) -> Outcome<&Copies> {
        let copies = self.config.copies.as_ref();
        copies.ok_or_else(|| "no copy of its pages is kept".into())
    }

    /// Leave every copy behind: the next ones are made by what is live now.
    pub(crate) fn renew_copies(&self) -> Outcome<()> {
        let Some(copies) = &self.config.copies else {
            return Ok(());
        };
        let before = fs::read_link(copies.link()).ok();
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let name = format!("{}-{now}", self.live_name()?);
        fs::create_dir_all(copies.epochs().join(&name))?;
        let wanted = PathBuf::from("epochs").join(&name);
        let draft = copies.root.join("of.new");
        let _ = fs::remove_file(&draft);
        symlink(&wanted, &draft)?;
        fs::rename(&draft, copies.link())?;
        // A request under way may still be reading the one before.
        for entry in fs::read_dir(copies.epochs())? {
            let known = PathBuf::from("epochs").join(entry?.file_name());
            if known != wanted && Some(&known) != before.as_ref() {
                fs::remove_dir_all(copies.root.join(known))?;
            }
        }
        Ok(())
    }

    fn live_name(&self) -> Outcome<String> {
        let live = nidril_static::status(&self.config.root)?.current;
        Ok(live.map_or("none".into(), |live| live.to_string()))
    }

    /// Leave the copies of another release behind, whatever changed it.
    pub fn tidy_copies(&self) -> Outcome<()> {
        let Some(copies) = &self.config.copies else {
            return Ok(());
        };
        let of = fs::read_link(copies.link()).unwrap_or_default();
        let name = of.file_name().and_then(|name| name.to_str());
        let release = name.and_then(|name| name.rsplit_once('-'));
        let is_live = release.map(|(release, _)| release) == Some(self.live_name()?.as_str());
        match is_live {
            true => Ok(()),
            false => self.renew_copies(),
        }
    }

    /// Have these pages made again, one after the other. The old ones stay until
    /// then.
    pub fn ask_copies(&self, paths: &[String]) -> Outcome<usize> {
        let copies = self.copies()?;
        if paths.is_empty() || paths.len() > MOST_ASKED {
            return Err(format!("from 1 to {MOST_ASKED} pages are asked for at a time").into());
        }
        if let Some(path) = paths.iter().find(|path| !copies.holds(path)) {
            let shown: String = path.escape_debug().take(100).collect();
            return Err(format!("no copy is kept of {shown}").into());
        }
        fs::create_dir_all(copies.queue())?;
        if fs::read_dir(copies.queue())?.count() + paths.len() > MOST_WAITING {
            return Err("too many pages are waiting".into());
        }
        for path in paths {
            put(&copies.queue().join(digest(path.as_bytes())), path)?;
        }
        Ok(paths.len())
    }

    /// Make the page that has been waiting for the longest time, if any.
    pub fn make_copy(&self) -> Outcome<Option<(String, Outcome<()>)>> {
        let Some(copies) = &self.config.copies else {
            return Ok(None);
        };
        let entries = match fs::read_dir(copies.queue()) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            entries => entries?,
        };
        let mut waiting = Vec::new();
        for entry in entries {
            let entry = entry?;
            // One that is still being written has another name.
            if entry.path().extension().is_some() {
                continue;
            }
            waiting.push((entry.metadata()?.modified()?, entry.path()));
        }
        let Some((_, file)) = waiting.into_iter().min() else {
            return Ok(None);
        };
        let path = fs::read_to_string(&file)?;
        // Taken off first: a call made from now on is another one.
        fs::remove_file(&file)?;
        if !copies.holds(&path) {
            return Ok(None);
        }
        let made = copies.make(&self.config.check_host, &path);
        Ok(Some((path, made)))
    }

    /// What is kept, and what could not be made again, in one line.
    pub fn told_copies(&self) -> Outcome<String> {
        let copies = self.copies()?;
        let (made, failing) = copies.journal()?;
        let failed = failing.first().map_or(String::new(), |failure| {
            format!(
                " page={} status={} since={}",
                failure.page, failure.status, failure.at
            )
        });
        Ok(format!(
            "state={} seconds={} made={made} failing={} at={}{failed}",
            if failing.is_empty() {
                "good"
            } else {
                "failing"
            },
            copies.seconds,
            failing.len(),
            seconds(SystemTime::now()),
        ))
    }

    pub(crate) fn tell_copies(&self) -> Outcome<()> {
        let Some(copies) = &self.config.copies else {
            return Ok(());
        };
        put(
            &copies.desk.join("copies"),
            &format!("{}\n", self.told_copies()?),
        )
    }
}

impl Config {
    pub(crate) fn are_copies_right(&self) -> bool {
        self.copies.as_ref().is_none_or(|copies| {
            copies.seconds > 0
                && !copies.paths.is_empty()
                && copies.paths.iter().all(|path| path.starts_with('/'))
        })
    }
}
