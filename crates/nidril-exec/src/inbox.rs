//! Requests another account answers, root most of the time. They are left in a
//! directory; its service reads each one again before doing anything.

use std::{
    fs, io,
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const ANSWERED_WITHIN: Duration = Duration::from_secs(20);
const ASKED_EVERY: Duration = Duration::from_millis(100);

/// Leave a request, and wait for what is said of it.
pub(crate) fn pass(request: &str, directory: &Path) -> Result<String, String> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    let id = format!("{now}-{}", COUNT.fetch_add(1, Ordering::Relaxed));
    let draft = directory.join("drafts").join(&id);
    fs::write(&draft, format!("{request}\n"))
        .and_then(|()| fs::rename(&draft, directory.join("inbox").join(&id)))
        .map_err(|e| format!("not passed on: {}", e.kind()))?;
    let answer = directory.join("done").join(&id);
    let start = Instant::now();
    while start.elapsed() < ANSWERED_WITHIN {
        match fs::read_to_string(&answer) {
            Ok(text) => {
                return match text.trim_end().split_once('\n') {
                    Some(("ok", said)) => Ok(said.into()),
                    Some(("failed", reason)) => Err(reason.into()),
                    _ => Err("the answer is not readable".into()),
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => sleep(ASKED_EVERY),
            Err(e) => return Err(format!("the answer is not readable: {}", e.kind())),
        }
    }
    Err("no answer in time: look at the state before asking again".into())
}
