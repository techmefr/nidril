//! The acting side of an agent: a separate process on a Unix socket that only
//! knows a closed list of typed actions on declared applications. No shell, no
//! path and no free-form command ever crosses the socket.

use nidril_core::Revision;
use rustix::net::sockopt::socket_peercred;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::IpAddr,
    os::unix::{
        fs::{FileTypeExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::Command,
    str::FromStr,
    time::Duration,
};

/// Room for a sealed value.
/// The host itself, where the name of an application is expected.
const DOORS: &str = "/run/nidril-doors/status";
/// One for each web port, and where the former proxy went.
const MOST_DOORS: usize = 3;
const HOST: &str = "host";
const MAX_REQUEST: u64 = 8 * 1024;
const MAX_REPLY: u64 = 4 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);
const JOURNAL_LINES: &str = "100";
/// What fits in a reply, with room for its first word.
const JOURNAL_BYTES: usize = 3500;
/// What is read of the kept journals, before masking.
const MAX_FOUND: u64 = 256 * 1024;
const MAX_WORDS: usize = 6;
/// What follows one of these on a journal line is not shown.
const SENSITIVE: [&str; 6] = [
    "password",
    "token",
    "secret",
    "authorization",
    "api_key",
    "apikey",
];

mod clone;
mod components;
mod databases;
mod decisions;
mod declare;
mod dns;
mod figures;
mod generation;
mod inbox;
mod journal;
pub mod procfile;
pub mod proposal;
pub mod recognise;
mod rules;
mod script;
mod silence;
mod stages;
mod upgrade;
mod variables;
pub use databases::Database;
pub use decisions::Decision;
pub use declare::{Change, Kind, Plan, APPLICATIONS};
pub use dns::Dns;
pub use generation::Generation;
use journal::Journal;
pub use script::Script;
pub use silence::Silence;
pub use stages::Step;
pub use upgrade::Upgrade;
pub use variables::Variable;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    /// Create, update or remove an application or a database.
    Declare(Change),
    /// What was created from the console.
    Declared,
    Status(String),
    /// Roll back only while `from` is still the live revision, so that a
    /// repeated request can never bring the bad release back.
    Rollback {
        application: String,
        from: Revision,
    },
    /// The last lines of the journal of one declared service.
    Logs(String),
    /// The lines of a service that hold these words, in the journals kept longer.
    Find {
        name: String,
        words: String,
    },
    /// How often a rule would have told something, over the measures kept.
    Foresee {
        name: String,
        rule: String,
    },
    /// A measure of an application, or of the host itself, over some hours.
    Draw {
        name: String,
        drawing: String,
    },
    /// State and resource use of one declared service.
    Inspect(String),
    /// Known vulnerabilities of one application, as last written by the scan.
    Vulnerabilities(String),
    /// Which applications hold a component of this name.
    Uses(String),
    /// What was decided of the known flaws, and whether it still stands.
    Decisions,
    /// Put off, accept or open again one known flaw.
    Decide(Decision),
    /// What a model said of that report, and what it was sent.
    Explanation(String),
    /// Which applications answer, as the tool in charge last saw them.
    Probes,
    /// Which applications ask for the sign-in, and which do not.
    Signin,
    /// The load of this host, now and over the last day.
    Metrics,
    /// What visitors asked of each application over the last day.
    Requests,
    /// How fast pages showed to those who visited them.
    Speed,
    /// The certificate served for each address, and its end.
    Certificates,
    /// What the security of this host looks like, and what lowers it.
    Audit,
    /// How the disks and the arrays of this host are.
    Disks,
    /// What takes the disk of this host, and what can be freed.
    Space,
    /// Who can open a session on this host, and with which keys.
    Accounts,
    /// Until when what runs here receives security fixes.
    Support,
    /// What the firewall lets in.
    Firewall,
    /// What is backed up, when, and whether it was restored.
    Backups,
    /// Put the data of one application back as it was in a copy, then decide of
    /// what was there: `undo` brings it back, `keep` erases it.
    Restore {
        name: String,
        what: String,
    },
    /// Where the addresses of this host point, and where they should.
    Dns,
    /// Have one point here, or where it did before.
    Point(Dns),
    /// Which packages the system runs, and which newer ones were prepared.
    System,
    /// Which systems this host keeps, and whether what runs was declared.
    Generations,
    /// Which scripts this host offers, and how the last ones ended.
    Scripts,
    /// Who is told what happens here, and what was sent.
    Events,
    /// Send one of them again.
    Resend(String),
    /// Start, stop or put aside one of them.
    Script(Script),
    /// Say the orders that would make another application like this one. Nothing is changed.
    Clone {
        name: String,
        to: String,
    },
    /// Give a group of variables a space for files, and what opens it.
    Files(String),
    /// Send a short message through the relay a group of variables describes.
    /// Read what a repository asks for itself. Nothing is changed.
    Propose {
        name: String,
        source: String,
        branch: String,
    },
    Mail {
        group: String,
        to: String,
    },
    /// What is not told for now, and until when.
    Silences,
    /// How the services that are only looked at are.
    Units,
    /// What tasks that run elsewhere said, and when each is due.
    Signals,
    /// The devices of the private network, and when each last came.
    Devices,
    /// The key of this host, and the lines to the others.
    Mesh,
    /// The key of this host, and the line to its gateway.
    Uplink,
    /// How a NAS of the house says it is.
    Nas(String),
    /// The domains brought by the customers of an application.
    Domains,
    /// What runs on this host without Nidril.
    Found,
    /// Take over a container started without Nidril, as a declared application.
    Adopt {
        engine: String,
        container: String,
        name: String,
    },
    /// Keep quiet about something, or tell it again.
    Silence(Silence),
    /// Move the whole system to other packages.
    Upgrade(Upgrade),
    /// Set one of its systems apart from the clean-ups, or no longer.
    Generation(Generation),
    /// Which databases may be opened or filled, and what was done of it.
    Databases,
    /// Open one for a while, shut it, or fill it from a file.
    Database(Database),
    /// Which images in use have a newer version.
    Updates,
    /// The branches shown beside each application, and where.
    /// The latest publications of an application.
    Builds(String),
    /// The pages seen of an application, and from where.
    Visits(String),
    /// The end of the journal of one of them, once what looks like a secret is masked.
    Build {
        name: String,
        id: u32,
        /// The line to read on from, while it is being written.
        from: Option<usize>,
    },
    Previews,
    /// How far each release shown by steps has gone, beside the live one.
    Stages,
    /// How the copies of its pages are doing, for each application.
    Copies,
    /// Which old release each application keeps for the pages it served.
    Pages,
    /// Go further with one of them, or give it up.
    Step(Step),
    /// The addresses the firewall refuses for having insisted.
    Blocked,
    /// Let one of them come back.
    Unblock(IpAddr),
    /// Set or remove a variable of an application; its value travels sealed.
    Variable(Variable),
    /// The names of the variables, and the key to seal a value with.
    Variables,
    /// The TCP ports this host listens on.
    Ports,
    /// What this executor accepts to act on.
    Capabilities,
    /// Start, stop or restart one declared service.
    Service {
        verb: Verb,
        name: String,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verb {
    Start,
    Stop,
    Restart,
}

impl Verb {
    fn word(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Refused;

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("action refused")
    }
}
impl std::error::Error for Refused {}

/// What marks one thing sent to one receiver.
fn is_delivery(text: &str) -> bool {
    text.len() == 12 && text.bytes().all(|b| b"0123456789abcdef".contains(&b))
}

/// Only what needs no quoting anywhere, which nearly all addresses are.
fn is_address(text: &str) -> bool {
    let Some((person, domain)) = text.split_once('@') else {
        return false;
    };
    let plain = |part: &str, more: &[u8]| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || more.contains(&b))
    };
    person.len() <= 64
        && domain.len() <= 190
        && plain(person, b"._+-")
        && plain(domain, b".-")
        && domain.contains('.')
}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The name a person gave to a container, which is not one of ours.
fn is_container(name: &str) -> bool {
    (1..=MOST_CONTAINER).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

/// The copy is always named: by the time it is approved, the last one may be another.
fn is_restorable(what: &str) -> bool {
    matches!(what, "undo" | "keep")
        || (8..=64).contains(&what.len())
            && what.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl FromStr for Action {
    type Err = Refused;

    fn from_str(text: &str) -> Result<Self, Refused> {
        let words: Vec<&str> = text.split(' ').collect();
        match words.as_slice() {
            ["status", name] if is_name(name) => Ok(Self::Status((*name).into())),
            ["logs", name] if is_name(name) => Ok(Self::Logs((*name).into())),
            ["find", name, words @ ..] if is_name(name) && is_search(words) => Ok(Self::Find {
                name: (*name).into(),
                words: words.join(" "),
            }),
            ["foresee", name, words @ ..] if is_name(name) && rules::is_rule(words) => {
                Ok(Self::Foresee {
                    name: (*name).into(),
                    rule: words.join(" "),
                })
            }
            ["draw", name, words @ ..]
                if is_name(name) && rules::is_drawing(*name == HOST, words) =>
            {
                Ok(Self::Draw {
                    name: (*name).into(),
                    drawing: words.join(" "),
                })
            }
            ["inspect", name] if is_name(name) => Ok(Self::Inspect((*name).into())),
            ["vulnerabilities", name] if is_name(name) => Ok(Self::Vulnerabilities((*name).into())),
            ["explanation", name] if is_name(name) => Ok(Self::Explanation((*name).into())),
            ["uses", text] if components::is_component(text) => Ok(Self::Uses((*text).into())),
            ["decisions"] => Ok(Self::Decisions),
            words @ ["postpone" | "accept" | "reopen", ..] => {
                Decision::parse(words).map(Self::Decide).ok_or(Refused)
            }
            ["probes"] => Ok(Self::Probes),
            ["signin"] => Ok(Self::Signin),
            ["metrics"] => Ok(Self::Metrics),
            ["requests"] => Ok(Self::Requests),
            ["speed"] => Ok(Self::Speed),
            ["certificates"] => Ok(Self::Certificates),
            ["audit"] => Ok(Self::Audit),
            ["disks"] => Ok(Self::Disks),
            ["space"] => Ok(Self::Space),
            ["accounts"] => Ok(Self::Accounts),
            ["support"] => Ok(Self::Support),
            ["firewall"] => Ok(Self::Firewall),
            ["backups"] => Ok(Self::Backups),
            ["restore", name, what] if is_name(name) && is_restorable(what) => Ok(Self::Restore {
                name: (*name).into(),
                what: (*what).into(),
            }),
            ["dns"] => Ok(Self::Dns),
            ["system"] => Ok(Self::System),
            ["generations"] => Ok(Self::Generations),
            ["scripts"] => Ok(Self::Scripts),
            ["events"] => Ok(Self::Events),
            ["resend", id] if is_delivery(id) => Ok(Self::Resend((*id).into())),
            ["files", group] if is_name(group) => Ok(Self::Files((*group).into())),
            ["propose", name, source, branch]
                if is_name(name) && declare::is_fetched(source) && declare::is_branch(branch) =>
            {
                Ok(Self::Propose {
                    name: (*name).into(),
                    source: (*source).into(),
                    branch: (*branch).into(),
                })
            }
            ["clone", name, to] if declare::is_name(name) && declare::is_name(to) => {
                Ok(Self::Clone {
                    name: (*name).into(),
                    to: (*to).into(),
                })
            }
            ["mail", group, to] if is_name(group) && is_address(to) => Ok(Self::Mail {
                group: (*group).into(),
                to: (*to).into(),
            }),
            ["silences"] => Ok(Self::Silences),
            ["signals"] => Ok(Self::Signals),
            ["devices"] => Ok(Self::Devices),
            ["uplink"] => Ok(Self::Uplink),
            ["mesh"] => Ok(Self::Mesh),
            ["nas", name] if is_name(name) => Ok(Self::Nas((*name).into())),
            ["domains"] => Ok(Self::Domains),
            ["found"] => Ok(Self::Found),
            ["adopt", engine @ ("docker" | "podman"), container, name]
                if is_container(container) && declare::is_name(name) =>
            {
                Ok(Self::Adopt {
                    engine: (*engine).into(),
                    container: (*container).into(),
                    name: (*name).into(),
                })
            }
            ["units"] => Ok(Self::Units),
            words @ ["silence" | "unsilence", ..] => {
                Silence::parse(words).map(Self::Silence).ok_or(Refused)
            }
            ["script", words @ ..] => Script::parse(words).map(Self::Script).ok_or(Refused),
            ["upgrade", words @ ..] => Upgrade::parse(words).map(Self::Upgrade).ok_or(Refused),
            ["generation", words @ ..] => Generation::parse(words)
                .map(Self::Generation)
                .ok_or(Refused),
            words @ ["point" | "unpoint", ..] => Dns::parse(words).map(Self::Point).ok_or(Refused),
            ["databases"] => Ok(Self::Databases),
            words @ ["lend" | "recall" | "load", ..] => {
                Database::parse(words).map(Self::Database).ok_or(Refused)
            }
            ["blocked"] => Ok(Self::Blocked),
            ["updates"] => Ok(Self::Updates),
            ["visits", name] if is_name(name) => Ok(Self::Visits((*name).into())),
            ["builds", name] if is_name(name) => Ok(Self::Builds((*name).into())),
            ["build", name, id] if is_name(name) => Ok(Self::Build {
                name: (*name).into(),
                id: id.parse().map_err(|_| Refused)?,
                from: None,
            }),
            ["build", name, id, from] if is_name(name) => Ok(Self::Build {
                name: (*name).into(),
                id: id.parse().map_err(|_| Refused)?,
                from: Some(from.parse().map_err(|_| Refused)?),
            }),
            ["previews"] => Ok(Self::Previews),
            ["stages"] => Ok(Self::Stages),
            ["pages"] => Ok(Self::Pages),
            ["copies"] => Ok(Self::Copies),
            words @ ["advance" | "abandon" | "drop" | "refresh" | "halt" | "rebuild" | "freeze"
            | "thaw" | "publish" | "promote", ..] => {
                Step::parse(words).map(Self::Step).ok_or(Refused)
            }
            ["unblock", address] => address.parse().map(Self::Unblock).map_err(|_| Refused),
            ["variables"] => Ok(Self::Variables),
            words @ ["set" | "unset" | "import" | "until" | "revoke", ..] => {
                Variable::parse(words).map(Self::Variable).ok_or(Refused)
            }
            ["ports"] => Ok(Self::Ports),
            [word @ ("start" | "stop" | "restart"), name] if is_name(name) => Ok(Self::Service {
                verb: match *word {
                    "start" => Verb::Start,
                    "stop" => Verb::Stop,
                    _ => Verb::Restart,
                },
                name: (*name).into(),
            }),
            ["capabilities"] => Ok(Self::Capabilities),
            ["declared"] => Ok(Self::Declared),
            words @ (["create", ..]
            | ["update", ..]
            | ["use", ..]
            | ["route", ..]
            | ["unroute", _]
            | ["redirect" | "unredirect", _, _]
            | ["open" | "close" | "warn" | "mount" | "unmount" | "vouch" | "cache"
            | "uncache" | "purge" | "connect" | "disconnect" | "scrape" | "unscrape"
            | "welcome" | "unwelcome" | "rule" | "unrule" | "indicate" | "unindicate"
            | "path" | "unpath", ..]
            | ["join" | "leave", ..]
            | ["share" | "unshare" | "announce" | "withdraw", ..]
            | ["previews", _, _]
            | ["stages", _, _, ..]
            | ["pages", _, _]
            | ["images", ..]
            | ["copies", _, _, ..]
            | ["schedule" | "unschedule" | "suspend" | "resume", ..]
            | ["follow" | "hold", ..]
            | ["limit" | "refuse" | "admit" | "maintain" | "before" | "after" | "proxy"
            | "header" | "unheader" | "key" | "unkey" | "sleep" | "attach" | "detach"
            | "hook" | "unhook" | "recipe" | "label" | "protect" | "unprotect"
            | "borrow" | "unborrow" | "peer" | "part" | "serve" | "unserve" | "reach"
            | "unreach" | "forward" | "unforward" | "reader" | "trust" | "distrust", ..]
            | ["measure" | "audience", _, _]
            | ["remove" | "together", ..]) => {
                Change::parse(words).map(Self::Declare).ok_or(Refused)
            }
            ["rollback", name, from] if is_name(name) => Ok(Self::Rollback {
                application: (*name).into(),
                from: from.parse().map_err(|_| Refused)?,
            }),
            _ => Err(Refused),
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Status(name) => write!(f, "status {name}"),
            Self::Logs(name) => write!(f, "logs {name}"),
            Self::Find { name, words } => write!(f, "find {name} {words}"),
            Self::Foresee { name, rule } => write!(f, "foresee {name} {rule}"),
            Self::Draw { name, drawing } => write!(f, "draw {name} {drawing}"),
            Self::Inspect(name) => write!(f, "inspect {name}"),
            Self::Vulnerabilities(name) => write!(f, "vulnerabilities {name}"),
            Self::Explanation(name) => write!(f, "explanation {name}"),
            Self::Uses(text) => write!(f, "uses {text}"),
            Self::Decisions => f.write_str("decisions"),
            Self::Decide(decision) => decision.fmt(f),
            Self::Variable(variable) => variable.fmt(f),
            Self::Variables => f.write_str("variables"),
            Self::Ports => f.write_str("ports"),
            Self::Capabilities => f.write_str("capabilities"),
            Self::Declare(change) => change.fmt(f),
            Self::Declared => f.write_str("declared"),
            Self::Probes => f.write_str("probes"),
            Self::Signin => f.write_str("signin"),
            Self::Metrics => f.write_str("metrics"),
            Self::Requests => f.write_str("requests"),
            Self::Speed => f.write_str("speed"),
            Self::Certificates => f.write_str("certificates"),
            Self::Audit => f.write_str("audit"),
            Self::Disks => f.write_str("disks"),
            Self::Space => f.write_str("space"),
            Self::Accounts => f.write_str("accounts"),
            Self::Support => f.write_str("support"),
            Self::Firewall => f.write_str("firewall"),
            Self::Backups => f.write_str("backups"),
            Self::Restore { name, what } => write!(f, "restore {name} {what}"),
            Self::Dns => f.write_str("dns"),
            Self::System => f.write_str("system"),
            Self::Generations => f.write_str("generations"),
            Self::Scripts => f.write_str("scripts"),
            Self::Events => f.write_str("events"),
            Self::Resend(id) => write!(f, "resend {id}"),
            Self::Files(group) => write!(f, "files {group}"),
            Self::Clone { name, to } => write!(f, "clone {name} {to}"),
            Self::Propose {
                name,
                source,
                branch,
            } => write!(f, "propose {name} {source} {branch}"),
            Self::Mail { group, to } => write!(f, "mail {group} {to}"),
            Self::Silences => f.write_str("silences"),
            Self::Signals => f.write_str("signals"),
            Self::Devices => f.write_str("devices"),
            Self::Uplink => f.write_str("uplink"),
            Self::Mesh => f.write_str("mesh"),
            Self::Nas(name) => write!(f, "nas {name}"),
            Self::Domains => f.write_str("domains"),
            Self::Found => f.write_str("found"),
            Self::Adopt {
                engine,
                container,
                name,
            } => write!(f, "adopt {engine} {container} {name}"),
            Self::Units => f.write_str("units"),
            Self::Silence(asked) => asked.fmt(f),
            Self::Script(asked) => asked.fmt(f),
            Self::Upgrade(asked) => asked.fmt(f),
            Self::Generation(asked) => asked.fmt(f),
            Self::Point(asked) => asked.fmt(f),
            Self::Databases => f.write_str("databases"),
            Self::Database(database) => database.fmt(f),
            Self::Blocked => f.write_str("blocked"),
            Self::Updates => f.write_str("updates"),
            Self::Visits(name) => write!(f, "visits {name}"),
            Self::Builds(name) => write!(f, "builds {name}"),
            Self::Build { name, id, from } => {
                write!(f, "build {name} {id}")?;
                from.map_or(Ok(()), |from| write!(f, " {from}"))
            }
            Self::Previews => f.write_str("previews"),
            Self::Stages => f.write_str("stages"),
            Self::Pages => f.write_str("pages"),
            Self::Copies => f.write_str("copies"),
            Self::Step(step) => step.fmt(f),
            Self::Unblock(address) => write!(f, "unblock {address}"),
            Self::Service { verb, name } => write!(f, "{} {name}", verb.word()),
            Self::Rollback { application, from } => write!(f, "rollback {application} {from}"),
        }
    }
}

/// The action as people read it: a sealed value is long and tells nothing.
pub fn shown(action: &str) -> String {
    match action.split(' ').collect::<Vec<_>>().as_slice() {
        ["set", name, variable, _] => format!("set {name} {variable} …"),
        ["import", name, variables, _] => format!("import {name} {variables} …"),
        ["lend", name, mode, hours, _] => format!("lend {name} {mode} {hours} …"),
        _ => action.into(),
    }
}

/// The applications this host accepts to act on, and where each one lives.
pub struct Executor {
    applications: BTreeMap<String, PathBuf>,
    /// Users allowed to ask. `None` leaves it to the socket's permissions.
    callers: Option<Vec<u32>>,
    /// Services whose journal may be read.
    journals: BTreeSet<String>,
    journalctl: PathBuf,
    systemctl: PathBuf,
    /// Services that may be started, stopped and restarted.
    managed: BTreeSet<String>,
    /// Where the kernel lists its sockets.
    net: PathBuf,
    /// Where creations asked from the console are written.
    declarations: Option<PathBuf>,
    scans: Option<PathBuf>,
    components: Option<PathBuf>,
    decisions: Option<PathBuf>,
    explanations: Option<PathBuf>,
    probes: Option<PathBuf>,
    kept: Option<PathBuf>,
    rules: Option<PathBuf>,
    signin: Option<PathBuf>,
    metrics: Option<PathBuf>,
    requests: Option<PathBuf>,
    certificates: Option<PathBuf>,
    /// Who holds the web ports, as the host last noted it.
    doors: PathBuf,
    audit: Option<PathBuf>,
    disks: Option<PathBuf>,
    space: Option<PathBuf>,
    accounts: Option<PathBuf>,
    support: Option<PathBuf>,
    firewall: Option<PathBuf>,
    backups: Option<PathBuf>,
    databases: Option<PathBuf>,
    dns: Option<PathBuf>,
    system: Option<PathBuf>,
    generations: Option<PathBuf>,
    scripts: Option<PathBuf>,
    events: Option<PathBuf>,
    files: Option<PathBuf>,
    mail: Option<PathBuf>,
    proposals: Option<PathBuf>,
    silences: Option<PathBuf>,
    signals: Option<PathBuf>,
    network: Option<PathBuf>,
    uplink: Option<PathBuf>,
    mesh: Option<PathBuf>,
    nas: Option<PathBuf>,
    domains: Option<PathBuf>,
    found: Option<PathBuf>,
    takes: bool,
    variables: Option<PathBuf>,
    guard: Option<PathBuf>,
    updates: Option<PathBuf>,
    previews: BTreeMap<String, (PathBuf, String)>,
    /// Where each application lists its publications.
    builds: BTreeMap<String, PathBuf>,
    desks: BTreeMap<String, PathBuf>,
    /// The same, for the old releases kept beside.
    pages: BTreeMap<String, PathBuf>,
    copies: BTreeMap<String, PathBuf>,
    allowed: declare::Allowed,
}

impl Executor {
    pub fn new<I>(applications: I) -> Result<Self, Refused>
    where
        I: IntoIterator<Item = (String, PathBuf)>,
    {
        let applications: BTreeMap<_, _> = applications.into_iter().collect();
        let valid = applications
            .iter()
            .all(|(name, root)| is_name(name) && root.is_absolute());
        let executor = Self {
            applications,
            callers: None,
            journals: BTreeSet::new(),
            journalctl: "journalctl".into(),
            systemctl: "systemctl".into(),
            managed: BTreeSet::new(),
            net: "/proc/net".into(),
            declarations: None,
            scans: None,
            components: None,
            decisions: None,
            explanations: None,
            probes: None,
            kept: None,
            rules: None,
            signin: None,
            metrics: None,
            requests: None,
            certificates: None,
            doors: DOORS.into(),
            audit: None,
            disks: None,
            space: None,
            accounts: None,
            support: None,
            firewall: None,
            backups: None,
            databases: None,
            dns: None,
            system: None,
            generations: None,
            scripts: None,
            events: None,
            files: None,
            mail: None,
            proposals: None,
            silences: None,
            signals: None,
            network: None,
            uplink: None,
            mesh: None,
            nas: None,
            domains: None,
            found: None,
            takes: false,
            variables: None,
            guard: None,
            updates: None,
            previews: BTreeMap::new(),
            builds: BTreeMap::new(),
            desks: BTreeMap::new(),
            pages: BTreeMap::new(),
            copies: BTreeMap::new(),
            allowed: declare::Allowed::default(),
        };
        valid.then_some(executor).ok_or(Refused)
    }

    /// Answer only these user ids, as the kernel reports them.
    pub fn only_from(mut self, users: Vec<u32>) -> Self {
        self.callers = Some(users);
        self
    }

    /// Allow reading the journals of these services, and no other.
    pub fn journals<I: IntoIterator<Item = String>>(mut self, names: I) -> Result<Self, Refused> {
        self.journals = names.into_iter().collect();
        let valid = self.journals.iter().all(|name| is_name(name));
        valid.then_some(self).ok_or(Refused)
    }

    /// Accept creations, written to this file for the system to apply.
    pub fn declaring(mut self, file: PathBuf) -> Self {
        self.declarations = Some(file);
        self
    }

    /// Show the reports the scan leaves in this directory.
    pub fn scanned(mut self, reports: PathBuf) -> Self {
        self.scans = Some(reports);
        self
    }

    /// Keep what is decided of the flaws of these reports in this directory.
    pub fn deciding(mut self, directory: PathBuf) -> Self {
        self.decisions = Some(directory);
        self
    }

    /// Show what a model said of these reports, kept in this directory.
    pub fn explained(mut self, explanations: PathBuf) -> Self {
        self.explanations = Some(explanations);
        self
    }

    /// Show what the probes saw, kept in this directory.
    pub fn probed(mut self, results: PathBuf) -> Self {
        self.probes = Some(results);
        self
    }

    /// Try the rules over the measures kept behind this socket.
    pub fn with_rules(mut self, socket: PathBuf) -> Self {
        self.rules = Some(socket);
        self
    }

    /// Search the journals kept behind this socket.
    pub fn keeping(mut self, socket: PathBuf) -> Self {
        self.kept = Some(socket);
        self
    }

    /// Show which images have a newer version, kept in this directory.
    pub fn watching(mut self, report: PathBuf) -> Self {
        self.updates = Some(report);
        self
    }

    /// Show which addresses are blocked, and let them back, through this directory.
    pub fn guarding(mut self, directory: PathBuf) -> Self {
        self.guard = Some(directory);
        self
    }

    /// Show who asks for the sign-in, kept in this directory.
    pub fn joined(mut self, report: PathBuf) -> Self {
        self.signin = Some(report);
        self.allowed.has_signin = true;
        self
    }

    /// Show the load of this host, kept in this directory.
    pub fn measured(mut self, results: PathBuf) -> Self {
        self.metrics = Some(results);
        self
    }

    /// Show what visitors ask of the applications, kept in this directory.
    pub fn visited(mut self, results: PathBuf) -> Self {
        self.requests = Some(results);
        self
    }

    /// Who holds the web ports is noted in this file.
    pub fn doors(mut self, status: PathBuf) -> Self {
        self.doors = status;
        self
    }

    /// Show which certificates are served, kept in this directory.
    pub fn certified(mut self, results: PathBuf) -> Self {
        self.certificates = Some(results);
        self
    }

    /// Show the security settings read on this host, kept in this directory.
    pub fn audited(mut self, results: PathBuf) -> Self {
        self.audit = Some(results);
        self
    }

    /// Show what takes the disk of this host, measured in this directory.
    pub fn with_space(mut self, results: PathBuf) -> Self {
        self.space = Some(results);
        self
    }

    /// Show the health of the disks read on this host, kept in this directory.
    pub fn with_disks(mut self, results: PathBuf) -> Self {
        self.disks = Some(results);
        self
    }

    /// Show who can open a session on this host, kept in this directory.
    pub fn with_accounts(mut self, results: PathBuf) -> Self {
        self.accounts = Some(results);
        self
    }

    /// Show until when what runs here receives security fixes, kept in this directory.
    pub fn with_support(mut self, results: PathBuf) -> Self {
        self.support = Some(results);
        self
    }

    /// Let containers be given these folders of other machines, and no other.
    pub fn sharing(mut self, names: Vec<String>) -> Self {
        self.allowed.shares = names;
        self
    }

    /// Let an application ask for a certificate, which the host knows the authority of.
    pub fn vouching(mut self) -> Self {
        self.allowed.has_authority = true;
        self
    }

    /// Let an application answer the domains its customers bring.
    pub fn welcoming(mut self) -> Self {
        self.allowed.has_terms = true;
        self
    }

    /// Let an application be opened to anyone, which is refused otherwise.
    pub fn publishing(mut self) -> Self {
        self.allowed.is_public = true;
        self
    }

    /// Let code be pushed to this host itself, by the holders of the keys declared.
    pub fn pushing(mut self) -> Self {
        self.allowed.can_push = true;
        self
    }

    /// Read repositories with keys of this host, whose public parts are told there.
    pub fn with_readers(mut self, directory: PathBuf) -> Self {
        self.allowed.readers = Some(directory);
        self
    }

    /// Let these TCP ports be opened, and no other.
    pub fn opening(mut self, ports: &str) -> Result<Self, Refused> {
        self.allowed.ports = ports
            .split(',')
            .map(|port| declare::port_of(port).ok_or(Refused))
            .collect::<Result<_, _>>()?;
        Ok(self)
    }

    /// Show the state of the backups, kept in this directory.
    pub fn saved(mut self, report: PathBuf) -> Self {
        self.backups = Some(report);
        self.allowed.has_backup = true;
        self
    }

    /// Have addresses pointed here, through this directory.
    pub fn pointing(mut self, directory: PathBuf) -> Self {
        self.dns = Some(directory);
        self
    }

    /// Give spaces for files through the service of this host, by this directory.
    pub fn with_files(mut self, directory: PathBuf) -> Self {
        self.files = Some(directory);
        self
    }

    /// Read the recipes of repositories through their service, by this directory.
    #[must_use]
    pub fn with_proposals(mut self, directory: PathBuf) -> Self {
        self.proposals = Some(directory);
        self
    }

    /// Try the mail relays of this host through its service, by this directory.
    pub fn with_mail(mut self, directory: PathBuf) -> Self {
        self.mail = Some(directory);
        self
    }

    /// Keep quiet about what is asked, through this directory.
    pub fn with_silences(mut self, directory: PathBuf) -> Self {
        self.silences = Some(directory);
        self
    }

    /// Show how the NAS of the house are, from this directory.
    #[must_use]
    pub fn with_nas(mut self, directory: PathBuf) -> Self {
        self.nas = Some(directory);
        self
    }

    /// Show the lines to the other hosts, kept in this directory.
    #[must_use]
    pub fn with_mesh(mut self, directory: PathBuf) -> Self {
        self.mesh = Some(directory);
        self
    }

    /// Show the line to the gateway, kept in this directory.
    #[must_use]
    pub fn with_uplink(mut self, directory: PathBuf) -> Self {
        self.uplink = Some(directory);
        self
    }

    /// Show what runs without Nidril, listed in this directory, and pass on there
    /// what is asked to be taken over when a service does it.
    #[must_use]
    pub fn with_found(mut self, directory: PathBuf, takes: bool) -> Self {
        self.found = Some(directory);
        self.takes = takes;
        self
    }

    /// Show the domains brought by customers, kept in this directory.
    #[must_use]
    pub fn with_domains(mut self, directory: PathBuf) -> Self {
        self.domains = Some(directory);
        self
    }

    /// Show the devices of the private network, kept in this directory.
    #[must_use]
    pub fn with_network(mut self, directory: PathBuf) -> Self {
        self.network = Some(directory);
        self.allowed.has_network = true;
        self
    }

    /// Show what tasks that run elsewhere said of themselves.
    #[must_use]
    pub fn with_signals(mut self, directory: PathBuf) -> Self {
        self.signals = Some(directory);
        self
    }

    /// Have what happened sent again, through this directory.
    pub fn with_events(mut self, directory: PathBuf) -> Self {
        self.events = Some(directory);
        self
    }

    /// Have the scripts of the host started, through this directory.
    pub fn with_scripts(mut self, directory: PathBuf) -> Self {
        self.scripts = Some(directory);
        self
    }

    /// Show the systems kept on this host, and have one set apart, through this
    /// directory.
    pub fn with_generations(mut self, directory: PathBuf) -> Self {
        self.generations = Some(directory);
        self
    }

    /// Have the packages of the system moved, through this directory.
    pub fn upgrading(mut self, directory: PathBuf) -> Self {
        self.system = Some(directory);
        self
    }

    /// Say what applications are made of, as listed in this directory.
    pub fn with_components(mut self, lists: PathBuf) -> Self {
        self.components = Some(lists);
        self
    }

    /// Have databases opened and filled, through this directory.
    pub fn lending(mut self, directory: PathBuf) -> Self {
        self.databases = Some(directory);
        self
    }

    /// Pass on variables, through this directory, to the service that opens them.
    pub fn setting(mut self, directory: PathBuf) -> Self {
        self.variables = Some(directory);
        self
    }

    /// Show what the firewall lets in, kept in this directory.
    pub fn walled(mut self, report: PathBuf) -> Self {
        self.firewall = Some(report);
        self
    }

    /// Where the reports are, and what was decided of them.
    fn judged(&self) -> Result<(&Path, &Path), String> {
        self.scans
            .as_deref()
            .zip(self.decisions.as_deref())
            .ok_or_else(|| "this is not enabled on this host".into())
    }

    fn report(directory: Option<&std::path::Path>, name: &str) -> Result<String, String> {
        let directory = directory.ok_or("this is not enabled on this host")?;
        let mut text = Vec::new();
        fs::File::open(directory.join(name))
            .map_err(|_| "nothing for this application yet")?
            .take(MAX_REPLY)
            .read_to_end(&mut text)
            .map_err(|e| format!("report unreadable: {e}"))?;
        Ok(first_lines(&String::from_utf8_lossy(&text)))
    }

    /// Where the pages seen of each application are told, once one is followed.
    fn visits(&self) -> Option<PathBuf> {
        let directory = self.requests.as_ref()?.join("visits");
        directory.is_dir().then_some(directory)
    }

    /// The applications that have a file in this directory.
    fn reported(directory: Option<&std::path::Path>) -> Vec<String> {
        let entries = directory.map(fs::read_dir);
        let Some(Ok(entries)) = entries else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| is_name(name))
            .collect();
        names.sort();
        names
    }

    fn declarations(&self) -> Result<&std::path::Path, String> {
        self.declarations
            .as_deref()
            .ok_or_else(|| "creation is not enabled on this host".into())
    }

    /// The program that reads journals.
    pub fn journal_reader(mut self, program: PathBuf) -> Self {
        self.journalctl = program;
        self
    }

    fn journal(&self, name: &str) -> Result<String, String> {
        if !self.journals.contains(name) {
            return Err("journal not declared".into());
        }
        let read = Command::new(&self.journalctl)
            .args(["--no-pager", "--quiet", "--output=short-iso", "--lines"])
            .args([JOURNAL_LINES, "--unit", &format!("{name}.service")])
            .output()
            .map_err(|e| format!("journal unreadable: {e}"))?;
        if !read.status.success() {
            return Err("journal unreadable".into());
        }
        Ok(newest(&String::from_utf8_lossy(&read.stdout)))
    }

    /// A word is looked for again once secrets are masked: otherwise guessing would
    /// tell what is hidden.
    fn find(&self, name: &str, words: &str) -> Result<String, String> {
        let socket = self
            .kept
            .as_ref()
            .ok_or("this is not enabled on this host")?;
        if !self.journals.contains(name) {
            return Err("journal not declared".into());
        }
        let told = asked(socket, &format!("{name} {words}"))
            .map_err(|e| format!("kept journals unreadable: {e}"))?;
        let Some(lines) = told.strip_prefix("ok\n") else {
            return Err("kept journals unreadable".into());
        };
        let wanted = words.to_ascii_lowercase();
        let shown: Vec<String> = lines
            .lines()
            .map(masked)
            .filter(|line| line.to_ascii_lowercase().contains(&wanted))
            .collect();
        Ok(newest(&shown.join("\n")))
    }

    fn foresee(&self, name: &str, rule: &str) -> Result<String, String> {
        let socket = self
            .rules
            .as_ref()
            .ok_or("this is not enabled on this host")?;
        let told = asked(socket, &format!("{name} {rule}"))
            .map_err(|e| format!("kept measures unreadable: {e}"))?;
        told.strip_prefix("ok\n")
            .map(|told| told.trim_end().into())
            .ok_or_else(|| "kept measures unreadable".into())
    }

    /// Allow starting, stopping and restarting these services, and no other.
    pub fn managing<I: IntoIterator<Item = String>>(mut self, names: I) -> Result<Self, Refused> {
        self.managed = names.into_iter().collect();
        let valid = self.managed.iter().all(|name| is_name(name));
        valid.then_some(self).ok_or(Refused)
    }

    fn manage(&self, verb: Verb, name: &str) -> Result<String, String> {
        if !self.managed.contains(name) {
            return Err("service not managed".into());
        }
        // These last longer than anyone waits: they are asked for, not followed.
        let is_asked = LONG.contains(&name) || name.starts_with("nidril-job-");
        let done = Command::new(&self.systemctl)
            .arg("--no-ask-password")
            .args(is_asked.then_some("--no-block"))
            .args([verb.word(), &format!("{name}.service")])
            .status()
            .map_err(|e| format!("service manager unreachable: {e}"))?;
        done.success()
            .then(|| {
                let end = if is_asked { "asked" } else { "done" };
                format!("{} {name}: {end}", verb.word())
            })
            .ok_or_else(|| format!("{} {name}: failed", verb.word()))
    }

    /// `<name> <unit> <state> <since>`, where a service that does not exist is `absent`.
    fn units(&self) -> Result<String, String> {
        let mut lines = Vec::new();
        for (name, unit) in declare::units(self.declarations()?)? {
            let shown = Command::new(&self.systemctl)
                .args(["show", &format!("{unit}.service"), "--no-pager"])
                .args([
                    "--timestamp=unix",
                    "--property=LoadState,ActiveState,StateChangeTimestamp",
                ])
                .output()
                .map_err(|e| format!("service unreadable: {e}"))?;
            let text = String::from_utf8_lossy(&shown.stdout);
            let of = |key: &str| {
                text.lines()
                    .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
                    .filter(|value| !value.is_empty())
            };
            let state = match (of("LoadState"), of("ActiveState")) {
                (Some("not-found"), _) => "absent",
                (_, Some(state)) if shown.status.success() => state,
                _ => "unknown",
            };
            let since = of("StateChangeTimestamp").map_or("-", |at| at.trim_start_matches('@'));
            lines.push(format!("{name} {unit} {state} {since}"));
        }
        Ok(lines.join("\n"))
    }

    /// The program that describes services, and where sockets are listed.
    pub fn system(mut self, systemctl: PathBuf, net: PathBuf) -> Self {
        (self.systemctl, self.net) = (systemctl, net);
        self
    }

    /// List the previews of an application: `<name>=<directory>=<address>`, where
    /// `*` stands for the preview.
    pub fn previewing(mut self, text: &str) -> Result<Self, &'static str> {
        const SHAPE: &str = "previews are <name>=<directory>=<address with *>";
        let (name, rest) = text.split_once('=').ok_or(SHAPE)?;
        let (directory, address) = rest.split_once('=').ok_or(SHAPE)?;
        if !is_name(name) || !address.contains('*') {
            return Err(SHAPE);
        }
        let shown = (PathBuf::from(directory), address.to_string());
        self.previews.insert(name.into(), shown);
        Ok(self)
    }

    /// Follow the releases an application shows by steps: `<name>=<directory>`.
    pub fn staging(mut self, text: &str) -> Result<Self, &'static str> {
        const SHAPE: &str = "stages are <name>=<directory>";
        let (name, desk) = text.split_once('=').ok_or(SHAPE)?;
        if !is_name(name) {
            return Err(SHAPE);
        }
        self.desks.insert(name.into(), desk.into());
        Ok(self)
    }

    /// Follow the old releases an application keeps: `<name>=<directory>`.
    pub fn keeping_pages(mut self, text: &str) -> Result<Self, &'static str> {
        const SHAPE: &str = "pages are <name>=<directory>";
        let (name, desk) = text.split_once('=').ok_or(SHAPE)?;
        if !is_name(name) {
            return Err(SHAPE);
        }
        self.pages.insert(name.into(), desk.into());
        Ok(self)
    }

    /// Follow the copies of the pages of an application: `<name>=<directory>`.
    pub fn copying_pages(mut self, text: &str) -> Result<Self, &'static str> {
        const SHAPE: &str = "copies are <name>=<directory>";
        let (name, desk) = text.split_once('=').ok_or(SHAPE)?;
        if !is_name(name) {
            return Err(SHAPE);
        }
        self.copies.insert(name.into(), desk.into());
        Ok(self)
    }

    /// List the publications of an application: `<name>=<directory>`.
    pub fn building(mut self, text: &str) -> Result<Self, String> {
        let (name, directory) = text
            .split_once('=')
            .filter(|(name, directory)| is_name(name) && Path::new(directory).is_absolute())
            .ok_or("publications are <name>=<directory>")?;
        self.builds.insert(name.into(), directory.into());
        Ok(self)
    }

    /// Each publisher reads what is left beside its publications.
    fn publishers(&self) -> BTreeMap<String, PathBuf> {
        self.builds
            .iter()
            .map(|(name, directory)| (name.clone(), directory.with_file_name("desk")))
            .collect()
    }

    fn published(&self, name: &str, file: &str) -> Result<String, String> {
        let directory = self
            .builds
            .get(name)
            .ok_or("no publication is listed for this application")?;
        fs::read(directory.join(file))
            .map(|text| String::from_utf8_lossy(&text).into_owned())
            .map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => "no publication of this number is kept".into(),
                _ => format!("publications unreadable: {}", e.kind()),
            })
    }

    fn overwritable(&self, name: &str) -> Result<(), String> {
        match &self.declarations {
            Some(file) => declare::overwritable(file, name),
            None => Ok(()),
        }
    }

    fn previews(&self) -> Result<String, String> {
        let (mut lines, mut versions) = (Vec::new(), Vec::new());
        for (name, (directory, address)) in &self.previews {
            let listed =
                fs::read_dir(directory).map_err(|e| format!("previews unreadable: {e}"))?;
            let mut shown: Vec<String> = listed
                .filter_map(Result::ok)
                .filter(|entry| entry.path().join("current").exists())
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|one| stages::is_preview(one))
                .collect();
            shown.sort();
            let line = |one: String| format!("{name} {one} {}", address.replace('*', &one));
            // What each one holds, for an order to name it.
            let held = fs::read_to_string(directory.with_file_name("desk").join("previews"));
            let held = held.unwrap_or_default();
            let held = held.lines().filter(|one| {
                let preview = one.split(' ').next().unwrap_or_default();
                stages::is_version(one) && shown.iter().any(|name| name == preview)
            });
            versions.extend(held.map(|one| format!("version {name} {one}")));
            lines.extend(shown.into_iter().map(line));
        }
        lines.extend(versions);
        Ok(first_lines(&lines.join("\n")))
    }

    fn inspect(&self, name: &str) -> Result<String, String> {
        if !self.journals.contains(name) {
            return Err("service not declared".into());
        }
        // Named properties only: the environment of a service is never asked.
        let shown = Command::new(&self.systemctl)
            .args([
                "show",
                &format!("{name}.service"),
                "--no-pager",
                "--timestamp=unix",
            ])
            .arg(format!("--property={}", PROPERTIES.join(",")))
            .output()
            .map_err(|e| format!("service unreadable: {e}"))?;
        if !shown.status.success() {
            return Err("service unreadable".into());
        }
        let shown = String::from_utf8_lossy(&shown.stdout);
        let kept = shown.lines().filter(|line| {
            line.split_once('=')
                .is_some_and(|(key, _)| PROPERTIES.contains(&key))
        });
        Ok(kept.collect::<Vec<_>>().join("\n"))
    }

    fn ports(&self) -> Result<String, String> {
        let mut found = BTreeSet::new();
        for table in ["tcp", "tcp6"] {
            let text = fs::read_to_string(self.net.join(table))
                .map_err(|e| format!("sockets unreadable: {e}"))?;
            found.extend(text.lines().skip(1).filter_map(listening));
        }
        let lines: Vec<String> = found
            .into_iter()
            .map(|(port, open)| {
                let reach = if open { "all addresses" } else { "one address" };
                format!("{port} {reach}")
            })
            .chain(self.doorkeepers())
            .collect();
        Ok(lines.join("\n"))
    }

    /// `held 443 traefik`, and `former <address>` when both proxies serve.
    fn doorkeepers(&self) -> Vec<String> {
        let told = fs::read_to_string(&self.doors).unwrap_or_default();
        let is_known = |line: &&str| matches!(line.split_once(' '), Some(("held" | "former", _)));
        let lines = told.lines().filter(is_known);
        lines.take(MOST_DOORS).map(String::from).collect()
    }

    fn capabilities(&self) -> String {
        let applications: Vec<&str> = self.applications.keys().map(String::as_str).collect();
        let services: Vec<&str> = self.journals.iter().map(String::as_str).collect();
        let mut changes = vec!["rollback"];
        if self.declarations.is_some() {
            changes.extend([
                "create", "update", "remove", "route", "limit", "refuse", "previews", "schedule",
                "stages", "pages", "images", "copies", "share", "measure", "redirect", "maintain",
                "before", "after", "proxy", "sleep", "attach", "hook", "recipe", "suspend",
                "audience", "announce", "forward", "label", "warn", "mount", "cache", "scrape",
                "rule", "indicate", "protect", "borrow", "reach", "path", "unroute", "clone",
            ]);
            changes.extend(self.allowed.has_signin.then_some("join"));
            changes.extend(self.allowed.has_backup.then_some("follow"));
            changes.extend(self.allowed.can_push.then_some("push"));
            changes.extend(self.allowed.readers.is_some().then_some("reader"));
            changes.extend(self.allowed.has_authority.then_some("vouch"));
            changes.extend(self.allowed.has_terms.then_some("welcome"));
            changes.extend((!self.allowed.shares.is_empty()).then_some("connect"));
            changes.extend(self.allowed.is_public.then_some("public"));
            changes.extend((!self.allowed.ports.is_empty()).then_some("open"));
        }
        changes.extend(self.allowed.has_backup.then_some("restore"));
        if self.dns.is_some() {
            changes.push("point");
        }
        if self.events.is_some() {
            changes.push("resend");
        }
        if self.files.is_some() {
            changes.push("files");
        }
        if self.mail.is_some() {
            changes.push("mail");
        }
        if self.proposals.is_some() {
            changes.push("propose");
        }
        if self.takes {
            changes.push("adopt");
        }
        if self.silences.is_some() {
            changes.push("silence");
        }
        if self.scripts.is_some() {
            changes.push("script");
        }
        if self.system.is_some() {
            changes.push("upgrade");
        }
        if self.generations.is_some() {
            changes.push("generation");
        }
        if self.databases.is_some() {
            changes.extend(["lend", "load"]);
        }
        let changes = changes.join(",");
        format!(
            "applications={}\nservices={}\nreads=status,logs,inspect,ports\nchanges={changes}\nmanaged={}",
            applications.join(","),
            services.join(","),
            self.managed.iter().map(String::as_str).collect::<Vec<_>>().join(",")
        ) + &[("scanned", &self.scans), ("explained", &self.explanations)]
            .into_iter()
            .filter(|(_, directory)| directory.is_some())
            .map(|(word, directory)| {
                let names = Self::reported(directory.as_deref());
                format!("\n{word}={}", names.join(","))
            })
            .collect::<String>()
            + self.judged().map_or("", |_| "\ndecisions=on")
            + self.probes.as_ref().map_or("", |_| "\nprobes=on")
            + self.kept.as_ref().map_or("", |_| "\nfind=on")
            + self.signin.as_ref().map_or("", |_| "\nsignin=on")
            + self.metrics.as_ref().map_or("", |_| "\nmetrics=on")
            + self.requests.as_ref().map_or("", |_| "\nrequests=on")
            + self.requests.as_ref().filter(|at| at.join(SPEED).is_file()).map_or("", |_| "\nspeed=on")
            + &self.visits().map_or(String::new(), |at| {
                format!("\nvisited={}", Self::reported(Some(&at)).join(","))
            })
            + self.certificates.as_ref().map_or("", |_| "\ncertificates=on")
            + self.audit.as_ref().map_or("", |_| "\naudit=on")
            + self.disks.as_ref().map_or("", |_| "\ndisks=on")
            + self.space.as_ref().map_or("", |_| "\nspace=on")
            + self.silences.as_ref().map_or("", |_| "\nsilences=on")
            + self.signals.as_ref().map_or("", |_| "\nsignals=on")
            + self.network.as_ref().map_or("", |_| "\ndevices=on")
            + self.uplink.as_ref().map_or("", |_| "\nuplink=on")
            + self.mesh.as_ref().map_or("", |_| "\nmesh=on")
            + &self.nas.as_deref().map_or_else(String::new, |directory| {
                format!("\nnas={}", Self::reported(Some(directory)).join(","))
            })
            + self.domains.as_ref().map_or("", |_| "\ndomains=on")
            + self.found.as_ref().map_or("", |_| "\nfound=on")
            + self.rules.as_ref().map_or("", |_| "\nrules=on\ndraws=on")
            + self.accounts.as_ref().map_or("", |_| "\naccounts=on")
            + self.support.as_ref().map_or("", |_| "\nsupport=on")
            + self.firewall.as_ref().map_or("", |_| "\nfirewall=on")
            + self.backups.as_ref().map_or("", |_| "\nbackups=on")
            + self.databases.as_ref().map_or("", |_| "\ndatabases=on")
            + self.components.as_ref().map_or("", |_| "\ncomponents=on")
            + self.dns.as_ref().map_or("", |_| "\ndns=on")
            + self.system.as_ref().map_or("", |_| "\nsystem=on")
            + self.generations.as_ref().map_or("", |_| "\ngenerations=on")
            + self.scripts.as_ref().map_or("", |_| "\nscripts=on")
            + self.events.as_ref().map_or("", |_| "\nevents=on")
            + self.variables.as_ref().map_or("", |_| "\nvariables=on")
            + self.guard.as_ref().map_or("", |_| "\nguard=on")
            + self.updates.as_ref().map_or("", |_| "\nupdates=on")
            + &(if self.builds.is_empty() {
                String::new()
            } else {
                let names: Vec<&str> = self.builds.keys().map(String::as_str).collect();
                format!("\nbuilds={}", names.join(","))
            })
            + &(if self.allowed.shares.is_empty() {
                String::new()
            } else {
                format!("\nshares={}", self.allowed.shares.join(","))
            })
            + if self.previews.is_empty() { "" } else { "\npreviews=on" }
            + if self.desks.is_empty() { "" } else { "\nstages=on" }
            + if self.pages.is_empty() { "" } else { "\npages=on" }
            + if self.copies.is_empty() { "" } else { "\ncopies=on" }
    }

    pub fn execute(&self, action: &Action) -> Result<String, String> {
        let name = match action {
            Action::Logs(name) => return self.journal(name),
            Action::Find { name, words } => return self.find(name, words),
            Action::Foresee { name, rule } => return self.foresee(name, rule),
            Action::Draw { name, drawing } => return self.foresee(name, drawing),
            Action::Inspect(name) => return self.inspect(name),
            Action::Vulnerabilities(name) => return Self::report(self.scans.as_deref(), name),
            Action::Explanation(name) => return Self::report(self.explanations.as_deref(), name),
            Action::Uses(text) => {
                let directory = self.components.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                let found = components::uses(text, &Self::reported(Some(directory)), directory)?;
                return Ok(first_lines(&found));
            }
            Action::Decisions => {
                let (reports, directory) = self.judged()?;
                return decisions::list(reports, directory);
            }
            Action::Decide(decision) => {
                let (reports, directory) = self.judged()?;
                return decision.write(reports, directory);
            }
            Action::Probes => return Self::report(self.probes.as_deref(), STATUS),
            Action::Signin => return Self::report(self.signin.as_deref(), STATUS),
            Action::Metrics => return Self::report(self.metrics.as_deref(), STATUS),
            Action::Requests => return Self::report(self.requests.as_deref(), STATUS),
            Action::Speed => return Self::report(self.requests.as_deref(), SPEED),
            Action::Certificates => return Self::report(self.certificates.as_deref(), STATUS),
            Action::Audit => return Self::report(self.audit.as_deref(), STATUS),
            Action::Disks => return Self::report(self.disks.as_deref(), STATUS),
            Action::Silences => return Self::report(self.silences.as_deref(), STATUS),
            Action::Signals => return Self::report(self.signals.as_deref(), STATUS),
            Action::Devices => return Self::report(self.network.as_deref(), STATUS),
            Action::Uplink => return Self::report(self.uplink.as_deref(), STATUS),
            Action::Mesh => return Self::report(self.mesh.as_deref(), STATUS),
            Action::Nas(name) => return Self::report(self.nas.as_deref(), name),
            Action::Domains => return Self::report(self.domains.as_deref(), STATUS),
            Action::Found => return Self::report(self.found.as_deref(), STATUS),
            Action::Adopt { name, .. } => {
                self.overwritable(name)?;
                let directory = self.found.as_deref().filter(|_| self.takes);
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&action.to_string(), directory);
            }
            Action::Silence(asked) => {
                let directory = self.silences.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&asked.to_string(), directory);
            }
            Action::Space => return Self::report(self.space.as_deref(), STATUS),
            Action::Accounts => return Self::report(self.accounts.as_deref(), STATUS),
            Action::Support => return Self::report(self.support.as_deref(), STATUS),
            Action::Firewall => return Self::report(self.firewall.as_deref(), STATUS),
            Action::Backups => return Self::report(self.backups.as_deref(), STATUS),
            Action::Restore { name, .. } => {
                self.overwritable(name)?;
                let directory = self.backups.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&action.to_string(), directory);
            }
            Action::Dns => return Self::report(self.dns.as_deref(), STATUS),
            Action::Point(asked) => {
                let directory = self.dns.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&asked.to_string(), directory);
            }
            Action::System => return Self::report(self.system.as_deref(), STATUS),
            Action::Generations => return Self::report(self.generations.as_deref(), STATUS),
            Action::Scripts => return Self::report(self.scripts.as_deref(), STATUS),
            Action::Events => return Self::report(self.events.as_deref(), STATUS),
            Action::Resend(_) => {
                let directory = self.events.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&action.to_string(), directory);
            }
            Action::Files(_) => {
                let directory = self.files.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&action.to_string(), directory);
            }
            Action::Propose { .. } => {
                let directory = self.proposals.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&action.to_string(), directory);
            }
            Action::Mail { .. } => {
                let directory = self.mail.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&action.to_string(), directory);
            }
            Action::Script(asked) => {
                let directory = self.scripts.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&asked.to_string(), directory);
            }
            Action::Upgrade(asked) => {
                let directory = self.system.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&asked.to_string(), directory);
            }
            Action::Generation(asked) => {
                let directory = self.generations.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&asked.to_string(), directory);
            }
            Action::Databases => return Self::report(self.databases.as_deref(), STATUS),
            Action::Database(database) => {
                let directory = self.databases.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                if let Database::Load { name, .. } = database {
                    self.overwritable(name)?;
                }
                return inbox::pass(&database.to_string(), directory);
            }
            Action::Variables => return Self::report(self.variables.as_deref(), STATUS),
            Action::Variable(variable) => {
                let directory = self.variables.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&variable.to_string(), directory);
            }
            Action::Updates => return Self::report(self.updates.as_deref(), STATUS),
            Action::Blocked => return Self::report(self.guard.as_deref(), STATUS),
            Action::Unblock(_) => {
                let directory = self.guard.as_deref();
                let directory = directory.ok_or("this is not enabled on this host")?;
                return inbox::pass(&action.to_string(), directory);
            }
            Action::Visits(name) => return Self::report(self.visits().as_deref(), name),
            Action::Builds(name) => {
                return self
                    .published(name, "board")
                    .map(|text| text.trim_end().into())
            }
            Action::Build { name, id, from } => {
                let file = self.published(name, &format!("log-{id}"))?;
                let journal = Journal::parse(&file);
                return Ok(match from {
                    Some(from) => journal.after(*from, masked),
                    None => newest(journal.text.trim_end()),
                });
            }
            Action::Previews => return self.previews(),
            Action::Stages => return stages::list(&self.desks, "status"),
            Action::Pages => return stages::list(&self.pages, "pages"),
            Action::Copies => return stages::list(&self.copies, "copies"),
            Action::Step(step @ Step::Refresh { .. }) => return step.pass(&self.copies),
            Action::Step(step @ Step::Drop { .. }) => return step.pass(&self.pages),
            Action::Step(
                step @ (Step::Halt { .. }
                | Step::Rebuild { .. }
                | Step::Freeze { .. }
                | Step::Thaw { .. }
                | Step::Publish { .. }
                | Step::Promote { .. }),
            ) => return step.pass(&self.publishers()),
            Action::Step(step) => return step.pass(&self.desks),
            Action::Ports => return self.ports(),
            Action::Capabilities => return Ok(self.capabilities()),
            // Said to every host when one is revoked, whatever it declares.
            Action::Declare(Change::Part(host)) if self.declarations.is_none() => {
                return Ok(declare::not_linked(host));
            }
            Action::Declare(change) => return change.write(self.declarations()?, &self.allowed),
            Action::Declared => {
                return declare::list(self.declarations()?, self.allowed.readers.as_deref())
            }
            Action::Clone { name, to } => return clone::plan(self.declarations()?, name, to),
            Action::Units => return self.units(),
            Action::Service { verb, name } => return self.manage(*verb, name),
            Action::Status(name) => name,
            Action::Rollback { application, .. } => application,
        };
        let root = self
            .applications
            .get(name)
            .ok_or_else(|| "unknown application".to_string())?;
        let status = match action {
            Action::Status(_) => nidril_static::status(root),
            Action::Rollback { from, .. } => nidril_static::rollback_from(root, from),
            Action::Logs(_)
            | Action::Find { .. }
            | Action::Foresee { .. }
            | Action::Draw { .. }
            | Action::Inspect(_)
            | Action::Vulnerabilities(_)
            | Action::Explanation(_)
            | Action::Uses(_)
            | Action::Decisions
            | Action::Decide(_)
            | Action::Probes
            | Action::Signin
            | Action::Metrics
            | Action::Requests
            | Action::Speed
            | Action::Certificates
            | Action::Audit
            | Action::Disks
            | Action::Space
            | Action::Silences
            | Action::Signals
            | Action::Devices
            | Action::Uplink
            | Action::Mesh
            | Action::Nas(_)
            | Action::Domains
            | Action::Found
            | Action::Adopt { .. }
            | Action::Silence(_)
            | Action::Accounts
            | Action::Support
            | Action::Firewall
            | Action::Backups
            | Action::Restore { .. }
            | Action::Dns
            | Action::Point(_)
            | Action::System
            | Action::Upgrade(_)
            | Action::Generations
            | Action::Generation(_)
            | Action::Scripts
            | Action::Script(_)
            | Action::Events
            | Action::Resend(_)
            | Action::Files(_)
            | Action::Mail { .. }
            | Action::Propose { .. }
            | Action::Clone { .. }
            | Action::Databases
            | Action::Database(_)
            | Action::Blocked
            | Action::Updates
            | Action::Visits(_)
            | Action::Builds(_)
            | Action::Build { .. }
            | Action::Previews
            | Action::Stages
            | Action::Pages
            | Action::Copies
            | Action::Step(_)
            | Action::Unblock(_)
            | Action::Variable(_)
            | Action::Variables
            | Action::Ports
            | Action::Capabilities
            | Action::Declare(_)
            | Action::Declared
            | Action::Units
            | Action::Service { .. } => return Err("not an application action".into()),
        }
        .map_err(|e| e.to_string())?;
        let text = |r: Option<Revision>| r.map_or_else(|| "none".into(), |r| r.to_string());
        Ok(format!(
            "current={} previous={}",
            text(status.current),
            text(status.previous)
        ))
    }

    fn answer(&self, mut stream: UnixStream) -> io::Result<()> {
        let caller = socket_peercred(&stream)?.uid.as_raw();
        if self.callers.as_ref().is_some_and(|c| !c.contains(&caller)) {
            eprintln!("caller uid={caller} refused");
            return Ok(());
        }
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let mut line = String::new();
        BufReader::new((&stream).take(MAX_REQUEST)).read_line(&mut line)?;
        if gone(&stream)? {
            // Nobody is waiting any more: running it now would go unreported.
            return Ok(());
        }
        // The service journal keeps who asked for what and how it ended. Only a
        // parsed action is printed: raw input never reaches the log.
        let outcome = match line.strip_suffix('\n').map(Action::from_str) {
            Some(Ok(action)) => {
                let shown = shown(&action.to_string());
                eprintln!("caller uid={caller} asks: {shown}");
                let outcome = self.execute(&action);
                let end = if outcome.is_ok() { "done" } else { "failed" };
                eprintln!("caller uid={caller} {end}: {shown}");
                outcome
            }
            _ => {
                eprintln!("caller uid={caller} sent an unknown request");
                Err(Refused.to_string())
            }
        };
        let reply = match outcome {
            Ok(output) => format!("ok\n{output}"),
            Err(reason) => format!("failed\n{reason}"),
        };
        stream.write_all(reply.as_bytes())
    }

    /// One request at a time, so two mutations never overlap on this host.
    pub fn serve(&self, listener: UnixListener) -> io::Result<()> {
        for stream in listener.incoming() {
            if let Err(e) = self.answer(stream?) {
                eprintln!("request lost: {e}");
            }
        }
        Ok(())
    }
}

const LONG: [&str; 3] = [
    "nidril-scan",
    "restic-backups-nidril",
    "nidril-backup-trial",
];
const STATUS: &str = "status";
const MOST_CONTAINER: usize = 63;
const SPEED: &str = "speed";

const PROPERTIES: [&str; 10] = [
    "ActiveState",
    "SubState",
    "MainPID",
    "NRestarts",
    "MemoryCurrent",
    "CPUUsageNSec",
    "TasksCurrent",
    "ActiveEnterTimestamp",
    "Result",
    "ExecMainExitTimestamp",
];

/// Whole lines from the start of a report, the most urgent ones, that fit.
fn first_lines(text: &str) -> String {
    let mut kept = String::new();
    for line in text.lines() {
        if kept.len() + line.len() >= JOURNAL_BYTES {
            break;
        }
        kept.push_str(line);
        kept.push('\n');
    }
    kept.trim_end().into()
}

/// Plain words, which mean nothing to the tools that look for them.
/// One question to a service of this host, and all it answers.
fn asked(socket: &Path, line: &str) -> io::Result<String> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.write_all(format!("{line}\n").as_bytes())?;
    let mut told = Vec::new();
    stream.take(MAX_FOUND).read_to_end(&mut told)?;
    Ok(String::from_utf8_lossy(&told).into_owned())
}

fn is_search(words: &[&str]) -> bool {
    let is_word = |word: &&str| {
        (1..=64).contains(&word.len())
            && word
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._:/@=-".contains(&b))
    };
    (1..=MAX_WORDS).contains(&words.len()) && words.iter().all(is_word)
}

/// The port of a listening socket, and whether it is bound to every address.
fn listening(line: &str) -> Option<(u16, bool)> {
    let mut fields = line.split_whitespace();
    let (address, port) = fields.nth(1)?.split_once(':')?;
    if fields.nth(1)? != "0A" {
        return None;
    }
    let port = u16::from_str_radix(port, 16).ok()?;
    Some((port, address.bytes().all(|b| b == b'0')))
}

/// Mask what looks like a secret. This lowers the risk, it does not remove it.
fn masked(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    SENSITIVE
        .iter()
        .filter_map(|word| lower.find(word).map(|at| at + word.len()))
        .min()
        .map_or_else(|| line.into(), |end| format!("{} [hidden]", &line[..end]))
}

/// The most recent lines that fit in a reply.
fn newest(journal: &str) -> String {
    let mut kept = Vec::new();
    let mut size = 0;
    for line in journal.lines().rev().map(masked) {
        size += line.len() + 1;
        if size > JOURNAL_BYTES {
            break;
        }
        kept.push(line);
    }
    kept.reverse();
    kept.join("\n")
}

/// A caller keeps its side open while it waits: end of stream means it left.
fn gone(mut stream: &UnixStream) -> io::Result<bool> {
    stream.set_nonblocking(true)?;
    let read = stream.read(&mut [0u8; 1]);
    stream.set_nonblocking(false)?;
    match read {
        Ok(0) => Ok(true),
        Ok(_) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(false),
        Err(e) => Err(e),
    }
}

/// Create the socket, reachable by its owner and group only. A socket left by a
/// stopped executor is replaced; a live one or any other file is not.
pub fn bind(path: &Path) -> io::Result<UnixListener> {
    let listener = match UnixListener::bind(path) {
        Err(e) if e.kind() == io::ErrorKind::AddrInUse && is_stale(path) => {
            fs::remove_file(path)?;
            UnixListener::bind(path)?
        }
        other => other?,
    };
    fs::set_permissions(path, fs::Permissions::from_mode(0o660))?;
    Ok(listener)
}

fn is_stale(path: &Path) -> bool {
    let socket = fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket());
    socket && UnixStream::connect(path).is_err_and(|e| e.kind() == io::ErrorKind::ConnectionRefused)
}

#[derive(Debug)]
pub enum RequestError {
    /// The executor was never reached: nothing was done.
    NotSent(io::Error),
    /// The request left but no readable answer came back: it may have run.
    InDoubt(io::Error),
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSent(e) => write!(f, "executor unreachable: {e}"),
            Self::InDoubt(e) => write!(f, "executor answer lost: {e}"),
        }
    }
}
impl std::error::Error for RequestError {}

/// Ask the executor. The inner result is its verdict.
pub fn request(socket: &Path, action: &Action) -> Result<Result<String, String>, RequestError> {
    let mut stream = UnixStream::connect(socket).map_err(RequestError::NotSent)?;
    let exchange = |stream: &mut UnixStream| -> io::Result<String> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        stream.write_all(format!("{action}\n").as_bytes())?;
        let mut reply = String::new();
        stream.take(MAX_REPLY).read_to_string(&mut reply)?;
        Ok(reply)
    };
    let reply = exchange(&mut stream).map_err(RequestError::InDoubt)?;
    match reply.split_once('\n') {
        Some(("ok", output)) => Ok(Ok(output.into())),
        Some(("failed", reason)) => Ok(Err(reason.into())),
        _ => Err(RequestError::InDoubt(io::ErrorKind::InvalidData.into())),
    }
}
