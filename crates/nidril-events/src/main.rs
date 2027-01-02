use nidril_events::{receivers, signature, sources, Book, Config, Delivery, Receiver};
use std::{
    env,
    error::Error,
    fs,
    io::Write,
    path::Path,
    process::{Command, ExitCode, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const USAGE: &str = "usage: nidril-events <configuration> <book> <report> [resend <id>]";

/// A value of a curl configuration: nothing in it may end the quotes.
fn quoted(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// The address may hold a secret: everything goes by the standard input.
fn send(to: &Receiver, what: &Delivery, now: u64) -> Option<u16> {
    let mut asked = format!(
        "url = \"{}\"\ndata-binary = \"{}\"\nheader = \"Content-Type: application/json\"\nheader = \"webhook-id: {}\"\nheader = \"webhook-timestamp: {now}\"\n",
        quoted(&to.url), quoted(&what.body), what.event
    );
    if let Some(key) = &to.key {
        let signed = signature::sign(key, &what.event, now, &what.body);
        asked += &format!("header = \"webhook-signature: {signed}\"\n");
    }
    let mut curl = Command::new("curl")
        .args(["-sS", "--proto", "=http,https", "-m", "10", "-o"])
        .args(["/dev/null", "-w", "%{http_code}", "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // It would name the address.
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    curl.stdin.take()?.write_all(asked.as_bytes()).ok()?;
    let answer = curl.wait_with_output().ok()?;
    let code = String::from_utf8(answer.stdout).ok()?.parse().ok()?;
    (code != 0).then_some(code)
}

fn run(config: &Path, kept: &Path, report: &Path, resent: Option<&str>) -> Result<String, String> {
    let told = |e: &dyn Error| e.to_string();
    let config: Config =
        serde_json::from_slice(&fs::read(config).map_err(|e| told(&e))?).map_err(|e| told(&e))?;
    let clock = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = clock.map_err(|e| told(&e))?.as_secs();
    let mut book = Book::load(kept).map_err(|e| told(&e))?;
    let (known, wrong) = receivers(&config);
    let answer = match resent {
        Some(id) => book.resend(id, now)?,
        None => {
            book.greet(&config.host, &known, now);
            sources::look(&mut book, &config, &known, now);
            String::new()
        }
    };
    // Written before anything leaves: a stop halfway sends twice, never nothing.
    book.save(kept).map_err(|e| told(&e))?;
    if resent.is_none() {
        book.deliver(&known, now, |to, what| send(to, what, now));
        book.save(kept).map_err(|e| told(&e))?;
    }
    let next = report.with_extension("next");
    fs::write(&next, book.report(&known, &wrong, now))
        .and_then(|()| fs::rename(&next, report))
        .map_err(|e| told(&e))?;
    Ok(answer)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match words[..] {
        [config, book, report] => run(config.as_ref(), book.as_ref(), report.as_ref(), None),
        [config, book, report, "resend", id] => {
            run(config.as_ref(), book.as_ref(), report.as_ref(), Some(id))
        }
        _ => Err(USAGE.into()),
    };
    match done {
        Ok(said) => {
            if !said.is_empty() {
                println!("{said}");
            }
            ExitCode::SUCCESS
        }
        Err(why) => {
            println!("{why}");
            ExitCode::FAILURE
        }
    }
}
