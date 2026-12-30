//! Ask the web server what it is really serving.

use crate::config::Config;
use std::{
    io::{Read, Write},
    net::TcpStream,
    thread,
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_REPLY: u64 = 64 * 1024;
const TRIES: u32 = 5;

/// The body of `GET path`, if the answer is 200.
fn get(config: &Config, path: &str) -> Option<String> {
    let mut stream = TcpStream::connect_timeout(&config.check, TIMEOUT).ok()?;
    stream.set_read_timeout(Some(TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(TIMEOUT)).ok()?;
    let request = format!(
        "GET {path} HTTP/1.0\r\nHost: {}\r\nConnection: close\r\n\r\n",
        config.check_host
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut reply = Vec::new();
    stream.take(MAX_REPLY).read_to_end(&mut reply).ok()?;
    let reply = String::from_utf8_lossy(&reply);
    let (head, body) = reply.split_once("\r\n\r\n")?;
    let status = head.split_whitespace().nth(1)?;
    (status == "200").then(|| body.to_string())
}

/// Whether the server answers with exactly this release: an older one that
/// still says 200 is not a success.
pub fn serves(config: &Config, release: &str) -> bool {
    (0..TRIES).any(|attempt| {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(200));
        }
        let file = format!("/{}", crate::RELEASE_FILE);
        get(config, &file).is_some_and(|body| body.trim() == release)
            && get(config, "/").is_some()
    })
}
