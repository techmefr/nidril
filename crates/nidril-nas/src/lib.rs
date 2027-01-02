//! How a NAS of the house is, by the API of its maker: nothing is installed on it.
//! Only the questions written here are asked, and none of them changes anything.

mod wire;

use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub type Outcome<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub const REFUSED: &str = "the key is refused";
const MOST_NAMES: usize = 8;
const MOST_ALERTS: usize = 5;
const MOST_TEXT: usize = 110;
const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Product {
    TrueNas,
    Unraid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nas {
    pub name: String,
    pub product: Product,
    pub host: String,
    pub port: u16,
    /// Who the key belongs to, for the product that asks.
    pub user: String,
    pub key: PathBuf,
    /// The one the NAS made for itself. Without it, a public one is expected.
    pub certificate: Option<PathBuf>,
    pub authorities: PathBuf,
}

/// The questions TrueNAS is asked once the key is taken.
const TRUENAS: [(&str, &str); 4] = [
    ("pools", "pool.query"),
    ("disks", "disk.query"),
    ("alerts", "alert.list"),
    ("apps", "app.query"),
];
const LOGIN: &str = "auth.login_ex";

/// Apart from each other: one the key does not open leaves the others.
const UNRAID: [(&str, &str); 4] = [
    (
        "pools",
        "query { array { state parities { name status numErrors } disks { name status numErrors } caches { name status numErrors } } }",
    ),
    (
        "alerts",
        "query { notifications { warningsAndAlerts { title subject importance } } }",
    ),
    ("apps", "query { docker { containers { names state autoStart } } }"),
    ("key", "query { me { roles } }"),
];

/// What was understood, in the words of the report.
#[derive(Default)]
struct Told {
    lines: Vec<String>,
    unread: Vec<&'static str>,
}

fn plain(text: &str, most: usize) -> String {
    let kept = text.chars().map(|c| match c {
        c if c.is_ascii_alphanumeric() || "._:/%-".contains(c) => c,
        _ => '_',
    });
    let kept: String = kept.take(most).collect();
    if kept.is_empty() {
        "-".into()
    } else {
        kept
    }
}

/// A sentence for a person, on one line.
fn sentence(text: &str) -> String {
    let mut is_tag = false;
    let kept: String = text
        .chars()
        .filter(|c| {
            let was_tag = is_tag;
            match c {
                '<' => is_tag = true,
                '>' => is_tag = false,
                _ => {}
            }
            !was_tag && *c != '<'
        })
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    words.join(" ").chars().take(MOST_TEXT).collect()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

impl Told {
    /// The worst come first, and the count tells the others.
    fn parts(&mut self, kind: &str, mut parts: Vec<(String, &'static str, String)>, total: usize) {
        let rank = |state: &str| ["bad", "worn", "good"].iter().position(|one| *one == state);
        parts.sort_by_key(|(name, state, _)| (rank(state), name.clone()));
        self.lines.push(format!("{kind}s {total}"));
        for (name, state, why) in parts.into_iter().take(MOST_NAMES) {
            let (name, why) = (plain(&name, 40), plain(&why, 40));
            self.lines.push(format!("{kind} {name} {state} {why}"));
        }
    }

    fn alerts(&mut self, alerts: Vec<(bool, String)>) {
        self.lines.push(format!("alerts {}", alerts.len()));
        let (serious, others): (Vec<_>, Vec<_>) = alerts.into_iter().partition(|(bad, _)| *bad);
        for (is_serious, text) in serious.into_iter().chain(others).take(MOST_ALERTS) {
            let level = if is_serious { "bad" } else { "worn" };
            self.lines
                .push(format!("alert {level} {}", sentence(&text)));
        }
    }

    fn rights(&mut self, roles: &[Value]) {
        let can_write = roles.iter().filter_map(Value::as_str).any(|role| {
            matches!(role, "ADMIN" | "CONNECT" | "FULL_ADMIN" | "SHARING_ADMIN")
                || role.ends_with("_WRITE")
        });
        let word = match (roles.is_empty(), can_write) {
            (true, _) => "unknown",
            (_, true) => "writes",
            _ => "reads",
        };
        self.lines.push(format!("key {word}"));
    }
}

/// The disks at the end of the branches of a pool, with what is wrong with them.
fn leaves(vdev: &Value, found: &mut Vec<(String, &'static str, String)>) {
    let children = list(&vdev["children"]);
    for child in children {
        leaves(child, found);
    }
    if !children.is_empty() {
        return;
    }
    let name = ["disk", "device", "name"]
        .iter()
        .find_map(|key| vdev[key].as_str());
    let name = name.unwrap_or("-").to_string();
    let errors: u64 = ["read_errors", "write_errors", "checksum_errors"]
        .iter()
        .filter_map(|key| vdev["stats"][key].as_u64())
        .sum();
    match vdev["status"].as_str() {
        Some("ONLINE" | "AVAIL") | None if errors == 0 => {}
        Some("ONLINE" | "AVAIL") | None => found.push((name, "worn", format!("errors:{errors}"))),
        Some(status) => found.push((name, "bad", status.to_lowercase())),
    }
}

fn truenas(
    part: &'static str,
    answer: &Value,
    told: &mut Told,
    hurt: &mut Vec<(String, &'static str, String)>,
) {
    match part {
        "pools" => {
            let pools = list(answer);
            let parts = pools.iter().map(|pool| {
                let status = pool["status"].as_str().unwrap_or("unknown").to_lowercase();
                let state = match (pool["healthy"] == true, pool["warning"] == true) {
                    (false, _) => "bad",
                    (_, true) => "worn",
                    _ => "good",
                };
                for group in pool["topology"].as_object().into_iter().flatten() {
                    for vdev in list(group.1) {
                        leaves(vdev, hurt);
                    }
                }
                let name = pool["name"].as_str().unwrap_or("-").to_string();
                let used = pool["allocated"].as_u64().zip(pool["size"].as_u64());
                let why = match used {
                    Some((used, size)) if size > 0 => {
                        format!("{status}:{}%", used.saturating_mul(100) / size)
                    }
                    _ => status,
                };
                (name, state, why)
            });
            let parts: Vec<_> = parts.collect();
            told.parts("pool", parts, pools.len());
        }
        "disks" => told.parts("disk", std::mem::take(hurt), list(answer).len()),
        "alerts" => told.alerts(
            list(answer)
                .iter()
                .filter(|one| one["dismissed"] != true)
                .filter(|one| !matches!(one["level"].as_str(), Some("INFO" | "NOTICE")))
                .map(|one| {
                    let text = one["formatted"].as_str().or(one["text"].as_str());
                    let is_serious = one["level"] != "WARNING";
                    (is_serious, text.unwrap_or("-").to_string())
                })
                .collect(),
        ),
        _ => {
            let apps = list(answer);
            let hurt = apps.iter().filter_map(|app| {
                let name = app["name"].as_str().unwrap_or("-").to_string();
                let state = app["state"].as_str()?;
                match state {
                    "CRASHED" => Some((name, "bad", "crashed".into())),
                    "RUNNING" => None,
                    other => Some((name, "worn", other.to_lowercase())),
                }
            });
            let hurt: Vec<_> = hurt.collect();
            told.parts("app", hurt, apps.len());
        }
    }
}

fn unraid(part: &'static str, answer: &Value, told: &mut Told) {
    match part {
        "pools" => {
            let array = &answer["array"];
            let state = array["state"].as_str().unwrap_or("unknown");
            let disks = ["parities", "disks", "caches"];
            let present: Vec<&Value> = disks
                .iter()
                .flat_map(|kind| list(&array[kind]))
                .filter(|disk| !matches!(disk["status"].as_str(), Some("DISK_NP")))
                .collect();
            let hurt: Vec<_> = present
                .iter()
                .filter_map(|disk| {
                    let name = disk["name"].as_str().unwrap_or("-").to_string();
                    // A large number is told as a text.
                    let errors = &disk["numErrors"];
                    let errors = errors
                        .as_u64()
                        .or_else(|| errors.as_str()?.parse().ok())
                        .unwrap_or(0);
                    match disk["status"].as_str() {
                        Some("DISK_OK") | None if errors == 0 => None,
                        Some("DISK_OK") | None => Some((name, "worn", format!("errors:{errors}"))),
                        Some(status) => Some((
                            name,
                            "bad",
                            status.trim_start_matches("DISK_").to_lowercase(),
                        )),
                    }
                })
                .collect();
            let is_hurt = hurt.iter().any(|(_, state, _)| *state == "bad");
            let word = match state {
                "STARTED" if is_hurt => "bad",
                "STARTED" => "good",
                "STOPPED" => "worn",
                _ => "bad",
            };
            let array = ("array".to_string(), word, state.to_lowercase());
            told.parts("pool", vec![array], 1);
            told.parts("disk", hurt, present.len());
        }
        "alerts" => told.alerts(
            list(&answer["notifications"]["warningsAndAlerts"])
                .iter()
                .map(|one| {
                    let word = |key: &str| one[key].as_str().unwrap_or_default();
                    let text = format!("{} {}", word("title"), word("subject"));
                    (one["importance"] == "ALERT", text)
                })
                .collect(),
        ),
        "apps" => {
            let apps = list(&answer["docker"]["containers"]);
            // One that is not started with the NAS is stopped on purpose.
            let stopped = apps
                .iter()
                .filter(|app| app["state"] != "RUNNING" && app["autoStart"] == true);
            let hurt = stopped.map(|app| {
                let name = app["names"][0].as_str().unwrap_or("-");
                let state = app["state"].as_str().unwrap_or("unknown").to_lowercase();
                (name.trim_start_matches('/').to_string(), "worn", state)
            });
            let hurt: Vec<_> = hurt.collect();
            told.parts("app", hurt, apps.len());
        }
        _ => told.rights(list(&answer["me"]["roles"])),
    }
}

/// One question, and the answer that goes with it: others may come in between.
fn ask(line: &mut wire::Messages, id: usize, method: &str, params: &Value) -> Outcome<Value> {
    line.say(
        &json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string(),
    )?;
    let end = Instant::now() + PATIENCE;
    while Instant::now() < end {
        let mut answer: Value = serde_json::from_slice(&line.hear()?)?;
        if answer["id"].as_u64() == Some(id as u64) {
            return match answer.get("error") {
                Some(error) if !error.is_null() => Err("this question is refused".into()),
                _ => Ok(answer["result"].take()),
            };
        }
    }
    Err("no answer to this question".into())
}

impl Nas {
    fn line(&self) -> Outcome<wire::Line> {
        wire::connect(
            &self.host,
            self.port,
            self.certificate.as_deref(),
            &self.authorities,
        )
    }

    fn read(&self) -> Outcome<Told> {
        let key = fs::read_to_string(&self.key)?;
        let key = key.trim();
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(REFUSED.into());
        }
        let mut told = Told::default();
        match self.product {
            Product::TrueNas => {
                let mut line = wire::Messages::open(self.line()?, &self.host, "/api/current")?;
                let login = json!([{ "mechanism": "API_KEY_PLAIN", "username": self.user, "api_key": key }]);
                let who = ask(&mut line, 0, LOGIN, &login)?;
                if who["response_type"] != "SUCCESS" {
                    return Err(REFUSED.into());
                }
                told.rights(list(&who["user_info"]["privilege"]["roles"]));
                let mut hurt = Vec::new();
                for (at, (part, method)) in TRUENAS.into_iter().enumerate() {
                    match ask(&mut line, at + 1, method, &json!([])) {
                        Ok(answer) => truenas(part, &answer, &mut told, &mut hurt),
                        Err(_) => told.unread.push(part),
                    }
                }
            }
            Product::Unraid => {
                for (part, query) in UNRAID {
                    let body = json!({ "query": query }).to_string();
                    let answer = wire::post(self.line()?, &self.host, "/graphql", key, &body)?;
                    let mut answer: Value = serde_json::from_slice(&answer)?;
                    if answer["data"].is_object() && answer["errors"].is_null() {
                        unraid(part, &answer["data"].take(), &mut told);
                    } else {
                        told.unread.push(part);
                    }
                }
                if told.unread.len() == UNRAID.len() {
                    return Err(REFUSED.into());
                }
            }
        }
        Ok(told)
    }

    /// What this NAS says of itself.
    #[must_use]
    pub fn report(&self, now: u64) -> String {
        let product = match self.product {
            Product::TrueNas => "truenas",
            Product::Unraid => "unraid",
        };
        let name = &self.name;
        let told = match self.read() {
            Ok(told) => told,
            Err(e) => {
                let word = if e.to_string() == REFUSED {
                    "refused"
                } else {
                    "silent"
                };
                eprintln!("{name}: {e}");
                return format!("nas {product} {word} {now}\n");
            }
        };
        let mut text = format!("nas {product} here {now}\n");
        for part in told.unread {
            let _ = writeln!(text, "unread {part}");
        }
        for line in told.lines {
            let _ = writeln!(text, "{line}");
        }
        text
    }
}

/// Ask each of them, and write what each says in a file of its own.
///
/// # Errors
/// When the settings cannot be read, or a report not written.
pub fn look(settings: &Path, reports: &Path, now: u64) -> Outcome<()> {
    let all: Vec<Nas> = serde_json::from_slice(&fs::read(settings)?)?;
    for entry in fs::read_dir(reports)? {
        let entry = entry?;
        if !all.iter().any(|nas| entry.file_name() == nas.name.as_str()) {
            fs::remove_file(entry.path())?;
        }
    }
    for nas in &all {
        let next = reports.join(format!(".{}", nas.name));
        fs::write(&next, nas.report(now))?;
        fs::rename(&next, reports.join(&nas.name))?;
    }
    Ok(())
}
