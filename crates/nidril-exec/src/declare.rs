//! Applications asked for from the console. Only a fixed shape is written down;
//! the system configuration reads it and checks it again.

use crate::{
    figures::{is_field, is_plain_header, Figure},
    rules::is_rule,
    stages::is_reason,
    variables::is_variable,
};
use nidril_core::environment_file::{is_public, says_secret};
use serde_json::{json, Map, Value};
use std::{
    collections::BTreeSet,
    fmt, fs, io,
    net::{IpAddr, Ipv4Addr},
    ops::RangeInclusive,
    path::{Path, PathBuf},
};

/// Stands for where the application answers, in place of one of its variables.
const ADDRESS: &str = "address";
const USUAL_ADDRESS: &str = "usual";
/// What is asked of visitors, or given to them: without an address, none of it holds.
const ADDRESSED: [(&str, &str); 22] = [
    ("redirects", "other addresses"),
    ("signin", "the sign-in"),
    ("vouched", "a certificate asked of visitors"),
    ("admitted", "the domains of customers"),
    ("limit", "a limit of requests"),
    ("refused", "refused visitors"),
    ("maintenance", "maintenance"),
    ("proxy", "bounds of requests"),
    ("headers", "headers"),
    ("cached", "answers kept"),
    ("moved", "paths sent elsewhere"),
    ("paths", "paths answered by another application"),
    ("copies", "copies of pages"),
    ("images", "resized images"),
    ("previews", "previews"),
    ("stages", "releases by steps"),
    ("pages", "pages already open"),
    ("sleep", "sleep without visitors"),
    ("measured", "the speed seen by visitors"),
    ("audience", "the audience"),
    ("hooks", "addresses that publish"),
    ("indicators", "figures of the portal"),
];
const MOST_BORROWED: usize = 12;
const PROTECTED: &str = "this is protected: lift the protection first";
/// Where ports of declared applications start: two for each.
const FIRST_PORT: u64 = 8600;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Site,
    Node,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::Node => "node",
        }
    }
}

/// The one entry that holds the ports opened from the console.
const FIREWALL: &str = "firewall";
/// The one entry that holds which usual alerts of the host are off.
const ALERTS: &str = "alerts";
const USUAL: [&str; 4] = ["disk", "memory", "load", "failures"];
const SIGNIN: &str = "signin";
const MOST_CIRCLES: usize = 8;
const MOST_MOUNTED: usize = 8;
const MOST_UNIT: usize = 120;
const MOST_REDIRECTS: usize = 20;
const MOST_REQUESTS: u32 = 100_000;
const MOST_HEADERS: usize = 30;
const MOST_MOVED: usize = 200;
/// Paths kept by one application, and for how long at most: thirty days.
const MOST_RULES: usize = 10;
const MOST_INDICATORS: usize = 4;
const MOST_CACHED: usize = 20;
const MOST_PATHS: usize = 20;
/// Parts and characters of a path that another application answers.
const MOST_PARTS: usize = 4;
const LONGEST_PATH: usize = 100;
const MOST_CACHED_SECONDS: u32 = 30 * 24 * 3600;
/// Everything under a path, and not this path alone.
const BELOW: &str = "/*";
/// What the host answers itself under the address of an application.
const OWN_PATHS: [&str; 4] = ["hooks", "_nidril", ".well-known", "oauth2"];
/// Minutes without a visitor before an application sleeps.
const NAPS: RangeInclusive<u32> = 1..=1440;
const MARIADB: &str = "mariadb";
/// Databases MariaDB keeps for itself.
const MARIADB_OWN: [&str; 5] = [
    "mysql",
    "sys",
    "test",
    "information-schema",
    "performance-schema",
];
const MOST_KEYS: usize = 20;
/// Versions of Node an application may ask for.
const NODES: [&str; 3] = ["22", "24", "26"];
/// Written in place of an address: the code is pushed to the host itself.
pub(crate) const PUSHED: &str = "push";
/// Each kind of public key taken, how it starts and how long it is.
const KEYS: [(&str, &str, usize); 3] = [
    ("ssh-ed25519", "AAAAC3NzaC1lZDI1NTE5AAAAI", 68),
    (
        "sk-ssh-ed25519@openssh.com",
        "AAAAGnNrLXNzaC1lZDI1NTE5QG9wZW5zc2guY29tAAAAI",
        0,
    ),
    (
        "ecdsa-sha2-nistp256",
        "AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABB",
        140,
    ),
];
const LONGEST_KEY: usize = 200;
/// How a repository read with a key of its own is written.
pub(crate) const SSH: &str = "ssh://git@";
/// Forges whose keys come with Nidril, in `nix/forges.nix`.
const KNOWN_FORGES: [&str; 3] = ["github.com", "gitlab.com", "codeberg.org"];
/// The same as `KEYS`, for a forge.
const FORGE_KEYS: [(&str, &str, RangeInclusive<usize>); 3] = [
    ("ssh-ed25519", "AAAAC3NzaC1lZDI1NTE5AAAAI", 68..=68),
    (
        "ecdsa-sha2-nistp256",
        "AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABB",
        140..=140,
    ),
    ("ssh-rsa", "AAAAB3NzaC1yc2E", 360..=1500),
];
/// Megabytes a visitor may send at once.
const BODIES: RangeInclusive<u32> = 1..=2048;
/// Seconds an application may take to answer.
const DELAYS: RangeInclusive<u32> = 1..=3600;
/// Said by the web server itself, or by the application for each visitor.
const OWN_HEADERS: [&str; 12] = [
    "connection",
    "content-encoding",
    "content-length",
    "content-type",
    "date",
    "keep-alive",
    "location",
    "server",
    "set-cookie",
    "trailer",
    "transfer-encoding",
    "upgrade",
];
const MOST_REFUSED: usize = 200;
const TASKED: [&str; 2] = ["node", "dockerfile"];
/// What runs code or an image, as `declared` calls it.
pub const APPLICATIONS: [&str; 5] = ["site", "node", "dockerfile", "compose", "image"];
const PREVIEWED: [&str; 4] = ["site", "node", "dockerfile", "compose"];
const MOST_SCHEDULES: usize = 20;
const MOST_STEPS: usize = 10;
/// A week: the web server forgets what nobody asked for since.
const MOST_KEPT: u32 = 604_800;
const MOST_PAGES: usize = 20;
const MOST_WIDTHS: usize = 16;
const MOST_QUALITIES: usize = 5;
const MOST_ORIGINS: usize = 8;
/// A week.
const MOST_MINUTES: u32 = 10_080;
/// Variables given to several applications, which each say they take them.
const GROUP: &str = "group";
const STATUS_PAGE: &str = "status";
const WATCH: &str = "watch";
const SIGNAL: &str = "signal";
const UNIT: &str = "unit";
const DEVICE: &str = "device";
const NETWORK: &str = "network";
const RELAY: &str = "relay";
const UPLINK: &str = "uplink";
/// The lines between hosts: what is lent to another one, and what is used there.
const MESH: &str = "mesh";
const MESH_RANGE: [u8; 2] = [10, 91];
/// What another host calls: the port of the application, this much higher.
const SERVED_ABOVE: u64 = 20_000;
const MOST_REACHED: usize = 12;
const NO_MESH: &str = "this host is not linked to others: give it an address first";
/// The host is the first of its private network, and the last number is for all.
const DEVICES: std::ops::RangeInclusive<u64> = 2..=254;
const PORTAL: &str = "portal";
const LINK: &str = "link";
const MOST_SHOWN: usize = 50;
const MOST_ADDRESS: usize = 200;
const MOST_GROUPS: usize = 8;
const CONFIGURED: [&str; 5] = ["site", "node", "dockerfile", "compose", "image"];
pub(crate) const BY_HAND: &str = "by-hand";
/// How often a task can be run.
pub(crate) const CREATED_TOGETHER: usize = 20;
const PACES: [&str; 9] = [
    "5min",
    "15min",
    "30min",
    "hourly",
    "daily",
    "weekly",
    "monthly",
    ON_DEMAND,
    ALL_THE_TIME,
];
/// The pace of a task that only runs when someone asks.
const ON_DEMAND: &str = "never";
/// That of a worker: it runs beside the application, and is started again when it ends.
const ALL_THE_TIME: &str = "always";

/// What the host lets the console do beyond private applications.
#[derive(Clone, Debug, Default)]
pub(crate) struct Allowed {
    pub(crate) is_public: bool,
    pub(crate) ports: Vec<u16>,
    pub(crate) has_signin: bool,
    pub(crate) has_network: bool,
    pub(crate) has_backup: bool,
    pub(crate) can_push: bool,
    pub(crate) has_authority: bool,
    pub(crate) has_terms: bool,
    pub(crate) shares: Vec<String>,
    /// Where the host tells the public part of the keys it reads repositories with.
    pub(crate) readers: Option<PathBuf>,
}

/// The shares of the visitors a release goes through, and how it does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    steps: Vec<u8>,
    /// Without a delay, each step is asked for.
    minutes: Option<u32>,
}

impl Plan {
    fn parse(steps: &str, pace: &str) -> Option<Self> {
        let shares = steps
            .split(',')
            .map(|step| {
                let share: u8 = step.parse().ok()?;
                (share.to_string() == step).then_some(share)
            })
            .collect::<Option<Vec<u8>>>()?;
        let is_growing = (2..=MOST_STEPS).contains(&shares.len())
            && shares[0] > 0
            && shares.last() == Some(&100)
            && shares.windows(2).all(|pair| pair[0] < pair[1]);
        let minutes = match pace {
            BY_HAND => None,
            _ => Some(minutes_of(pace)?),
        };
        is_growing.then_some(Self {
            steps: shares,
            minutes,
        })
    }
}

/// Pages that are the same for everyone, and how long a copy of them is good.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Kept {
    seconds: u32,
    paths: Vec<String>,
}

impl Kept {
    fn parse(seconds: &str, paths: &[&str]) -> Option<Self> {
        let number: u32 = seconds.parse().ok()?;
        let is_delay = (1..=MOST_KEPT).contains(&number) && number.to_string() == seconds;
        let is_plain = (0..paths.len()).all(|at| !paths[..at].contains(&paths[at]));
        let are_pages = (1..=MOST_PAGES).contains(&paths.len()) && is_plain;
        let is_right = is_delay && are_pages && paths.iter().all(|path| is_page(path));
        is_right.then(|| Self {
            seconds: number,
            paths: paths.iter().map(|path| path.to_string()).collect(),
        })
    }
}

/// An address of the application itself: these others belong to the host.
fn is_page(path: &str) -> bool {
    const RESERVED: [&str; 3] = ["_nidril", "hooks", "oauth2"];
    let is_part = |part: &str| {
        !["", ".", ".."].contains(&part)
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._~-".contains(&b))
    };
    let Some(rest) = path.strip_prefix('/').filter(|_| path.len() <= 200) else {
        return false;
    };
    let first = rest.split('/').next().unwrap_or_default();
    path == "/" || (!RESERVED.contains(&first) && rest.split('/').all(is_part))
}

/// The images an application lets be made: nothing else is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sizes {
    widths: Vec<u16>,
    qualities: Vec<u16>,
    /// Other hosts whose images are accepted.
    origins: Vec<String>,
}

impl Sizes {
    fn parse(widths: &str, qualities: &str, origins: &[&str]) -> Option<Self> {
        let numbers = |text: &str, most: usize, range: RangeInclusive<u16>| {
            let found = text
                .split(',')
                .map(|word| {
                    let number: u16 = word.parse().ok()?;
                    (range.contains(&number) && number.to_string() == word).then_some(number)
                })
                .collect::<Option<Vec<u16>>>()?;
            let is_plain = (0..found.len()).all(|at| !found[..at].contains(&found[at]));
            (is_plain && found.len() <= most).then_some(found)
        };
        let is_known = origins.len() <= MOST_ORIGINS && origins.iter().all(|host| is_domain(host));
        is_known.then_some(())?;
        Some(Self {
            widths: numbers(widths, MOST_WIDTHS, 16..=3840)?,
            qualities: numbers(qualities, MOST_QUALITIES, 1..=100)?,
            origins: origins.iter().map(|host| host.to_string()).collect(),
        })
    }
}

impl fmt::Display for Sizes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let listed = |numbers: &[u16]| {
            let words: Vec<String> = numbers.iter().map(u16::to_string).collect();
            words.join(",")
        };
        write!(f, "{} {}", listed(&self.widths), listed(&self.qualities))?;
        self.origins
            .iter()
            .try_for_each(|host| write!(f, " {host}"))
    }
}

fn minutes_of(word: &str) -> Option<u32> {
    let minutes: u32 = word.parse().ok()?;
    ((1..=MOST_MINUTES).contains(&minutes) && minutes.to_string() == word).then_some(minutes)
}

impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let steps: Vec<String> = self.steps.iter().map(u8::to_string).collect();
        let pace = self
            .minutes
            .map_or(BY_HAND.into(), |minutes| minutes.to_string());
        write!(f, "{} {pace}", steps.join(","))
    }
}

/// Who answers a path. Without `is_stripped`, it sees the path whole. With
/// `is_opened`, a private one is meant to be reached by a public address.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Answer {
    target: String,
    is_stripped: bool,
    is_opened: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Change {
    /// Several changes about one application, made in one go or not at all.
    Together {
        name: String,
        changes: Vec<Change>,
    },
    Application {
        kind: Kind,
        name: String,
        source: String,
        branch: String,
        database: bool,
        cache: bool,
    },
    Database(String),
    /// The same, by MariaDB, for what was written for MySQL.
    MariaDb(String),
    Group(String),
    /// A repository whose Dockerfile is built on the host.
    Dockerfile {
        name: String,
        source: String,
        branch: String,
        port: u16,
        data: Option<String>,
    },
    /// A repository whose Compose file is run; one of its services answers.
    Compose {
        name: String,
        source: String,
        branch: String,
        entry: String,
        port: u16,
    },
    /// A container from a registry, reached on one of its ports.
    Image {
        name: String,
        image: String,
        port: u16,
        data: Option<String>,
        /// In MiB, when it takes more than what containers are given.
        memory: Option<u16>,
    },
    /// Give a role to one of the tools that can hold it, instead of another.
    Use {
        role: String,
        tool: String,
    },
    /// The address of an application, and whether anyone may reach it.
    Route {
        name: String,
        domain: String,
        is_public: bool,
    },
    /// Answer nobody from outside any more, or take the usual address back.
    Unroute {
        name: String,
        is_unrouted: bool,
    },
    /// Send another address to the one of the application, or stop doing so.
    Redirect {
        name: String,
        domain: String,
        is_sent: bool,
    },
    /// Ask for the sign-in of the host before the application, or stop asking.
    Join {
        name: String,
        is_joined: bool,
        /// Only who is in one of these groups comes in. Without any, whoever signs in.
        groups: Vec<String>,
    },
    /// A page that tells anyone whether chosen applications answer.
    StatusPage(String),
    /// A page of tiles, where each person finds what is open to them.
    Portal(String),
    /// An address the portal shows too, to everyone or to the groups named.
    Link {
        name: String,
        address: String,
        groups: Vec<String>,
    },
    /// Call an address that is not one of this host, and tell when it stops answering.
    Watch {
        name: String,
        address: String,
    },
    /// A public address of this host, that a device of its private network serves.
    Relay {
        name: String,
        domain: String,
        device: String,
        is_secure: bool,
    },
    /// The gateway this host calls, and is visited through.
    Uplink {
        name: String,
        endpoint: String,
        key: String,
        address: Ipv4Addr,
    },
    /// A device that may come in by the private network, by its public key.
    Device {
        name: String,
        key: String,
    },
    /// Wait for a task that runs elsewhere to call, at least this often. Of its
    /// A service of the host that is not of Nidril: looked at, never acted on.
    Unit {
        name: String,
        unit: String,
    },
    /// address only a SHA-256 is kept.
    Signal {
        name: String,
        every: String,
        digest: String,
    },
    /// Show an application on such a page, or take it off.
    Announce {
        page: String,
        name: String,
        is_shown: bool,
    },
    /// Give the variables of a group to an application, or stop doing so.
    Share {
        group: String,
        name: String,
        is_shared: bool,
    },
    /// Run a script of its package.json from time to time, or stop doing so.
    Schedule {
        name: String,
        script: String,
        pace: Option<String>,
    },
    /// Let the times of a task pass without running it, or stop doing so.
    Suspend {
        name: String,
        script: String,
        is_suspended: bool,
    },
    /// Run its other branches beside it, or stop doing so.
    Previews {
        name: String,
        is_on: bool,
    },
    /// Show its releases to a growing share of the visitors, or to everyone at once.
    Stages {
        name: String,
        plan: Option<Plan>,
    },
    /// Keep each page open on the release that served it, for this many minutes.
    Pages {
        name: String,
        minutes: Option<u32>,
    },
    /// Let the web server answer with copies of these pages.
    Copies {
        name: String,
        kept: Option<Kept>,
    },
    /// Let its images be resized on request, within what is said here.
    Images {
        name: String,
        sizes: Option<Sizes>,
    },
    /// Take the newer versions of its image at night, or only when asked.
    Follow {
        name: String,
        is_followed: bool,
    },
    /// Run a script of each release before it is served, or none.
    Before {
        name: String,
        script: Option<String>,
    },
    /// Run a script of each release once it is served, or none.
    After {
        name: String,
        script: Option<String>,
    },
    /// Let the holder of this public key push to it, or no longer.
    Key {
        name: String,
        label: String,
        key: Option<String>,
    },
    /// How it is built and started: nothing given, as projects of its kind are.
    Recipe {
        name: String,
        given: Vec<(String, String)>,
    },
    /// Let a secret address publish an application: only its SHA-256 is kept.
    Hook {
        name: String,
        label: String,
        digest: Option<String>,
    },
    /// Neither removed, restored over nor loaded into, until this is lifted.
    Protect {
        name: String,
        is_protected: bool,
    },
    /// Give an application, under names of its own, some variables of another
    /// one: nothing is copied by hand, and a new value follows. None at all
    /// takes them back.
    Borrow {
        name: String,
        owner: String,
        names: Vec<(String, String)>,
    },
    /// The address of this host among those linked together.
    Mesh(Ipv4Addr),
    /// Another host, which this one calls and answers directly.
    Peer {
        host: String,
        key: String,
        address: Ipv4Addr,
        endpoint: Option<String>,
    },
    /// Forget another host, with what it was lent and what was used there.
    Part(String),
    /// Let another host use an application, or no longer.
    Serve {
        name: String,
        host: String,
        is_served: bool,
    },
    /// Give an application, in a variable, the address of one that another host
    /// lends. It alone may call there.
    Reach {
        name: String,
        variable: String,
        place: Option<(String, String, u32)>,
    },
    /// What bears the same label is published together.
    Label {
        name: String,
        labels: Vec<String>,
    },
    /// Give an application a database created apart, or take it back.
    Attach {
        name: String,
        database: Option<String>,
    },
    /// See the files another container keeps, without changing them.
    Mount {
        name: String,
        owner: String,
        folder: Option<String>,
    },
    /// Stop it after some minutes without a visitor: the next one starts it again.
    Sleep {
        name: String,
        minutes: Option<u32>,
    },
    /// The megabytes of a request and the seconds of an answer, at most.
    Proxy {
        name: String,
        bounds: Option<(u32, u32)>,
    },
    /// A header added to every answer, in place of the application's own.
    Header {
        name: String,
        header: String,
        value: Option<String>,
    },
    /// How many requests a visitor may make in a minute, or as many as they want.
    Limit {
        name: String,
        rate: Option<u32>,
    },
    /// Answer visitors that it is closed for now, with a few words, or open again.
    Maintain {
        name: String,
        notice: Option<String>,
    },
    /// Send a path elsewhere, for good or for now, or stop doing so.
    Forward {
        name: String,
        from: String,
        to: Option<(String, bool)>,
    },
    /// Let the pages say that they were seen, or stop doing so.
    Audience {
        name: String,
        is_followed: bool,
    },
    /// Show a figure an application tells on its tile of the portal, or no longer.
    Indicate {
        name: String,
        label: String,
        figure: Option<Figure>,
    },
    /// Tell when what an application measures goes beyond a bound, or no longer.
    Rule {
        name: String,
        label: String,
        rule: Option<String>,
    },
    /// Collect what an application measures of itself at a path, or no longer.
    /// Domains its customers bring, each with a certificate once it says it knows it.
    Admit {
        name: String,
        path: Option<String>,
    },
    Scrape {
        name: String,
        path: Option<String>,
    },
    /// Let a container read and write a folder of another machine, or no longer.
    Connect {
        name: String,
        share: String,
        folder: Option<String>,
    },
    /// Keep the answers of some paths for so many seconds, or ask each time again.
    Cache {
        name: String,
        path: String,
        seconds: Option<u32>,
    },
    /// Let another application of the host answer a path of this address and all
    /// there is below it, or no longer.
    Path {
        name: String,
        path: String,
        answer: Option<Answer>,
    },
    /// Forget the answers kept so far: what is asked next is asked of the application.
    Purge(String),
    /// Make another key to read the repository with, or keep none.
    Reader {
        name: String,
        is_made: bool,
    },
    /// Accept the key of a forge, as someone compared it, or no longer.
    Trust {
        name: String,
        key: Option<String>,
    },
    /// Ask visitors for a certificate of the authority of the host, or stop doing so.
    Vouch {
        name: String,
        is_asked: bool,
    },
    /// Let the pages say how fast they showed, or stop doing so.
    Measure {
        name: String,
        is_measured: bool,
    },
    /// Refuse an address or a network before the application, or stop doing so.
    Visitor {
        name: String,
        address: String,
        is_refused: bool,
    },
    /// Let a TCP port in, or stop doing so.
    Port {
        number: u16,
        is_open: bool,
    },
    /// Tell a usual problem of the host, or stop doing so.
    Warn {
        rule: String,
        is_on: bool,
    },
    /// Take what the tag of an image points to now.
    Update(String),
    /// Stop serving it. Databases and files stay on the host.
    Remove(String),
}

/// The roles of a host, and the tools that can hold each.
const ROLES: [(&str, &[&str]); 9] = [
    (NETWORK, &["wireguard"]),
    ("files", &["garage", "versitygw"]),
    ("logs", &["victorialogs", "loki"]),
    ("signin", &["pocket-id", "authelia"]),
    ("guard", &["fail2ban", "crowdsec"]),
    ("registry", &["distribution"]),
    ("vault", &["openbao"]),
    ("probes", &["gatus", "uptime-kuma"]),
    ("metrics", &["prometheus", "victoriametrics"]),
];

fn is_brick(role: &str, tool: &str) -> bool {
    ROLES
        .iter()
        .any(|(name, tools)| *name == role && tools.contains(&tool))
}

fn number_in(text: &str, range: RangeInclusive<u32>) -> Option<u32> {
    let number: u32 = text.parse().ok()?;
    (range.contains(&number) && number.to_string() == text).then_some(number)
}

fn is_header(text: &str) -> bool {
    text.len() <= 64
        && text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !OWN_HEADERS.contains(&text.to_ascii_lowercase().as_str())
}

/// A path as it is asked, which the web server does not read as anything more.
fn is_path(text: &str) -> bool {
    let is_plain = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._~%-".contains(&b))
    };
    let Some(inner) = text.strip_prefix('/') else {
        return false;
    };
    let inner = inner.strip_suffix('/').unwrap_or(inner);
    text.len() <= 200 && (text == "/" || inner.split('/').all(is_plain))
}

/// A path that is sent elsewhere, alone or with all there is below it.
fn is_moved(text: &str) -> bool {
    let path = text.strip_suffix(BELOW).unwrap_or(text);
    let first = path.split('/').nth(1).unwrap_or_default();
    path != "/" && is_path(path) && !path.ends_with('/') && !OWN_PATHS.contains(&first)
}

/// A path that another application answers. Nothing in it is read in two ways.
fn is_answered(text: &str) -> bool {
    is_moved(text)
        && !text.contains(['%', '*'])
        && text.len() <= LONGEST_PATH
        && text.matches('/').count() <= MOST_PARTS
}

/// Where it is sent: another path, or one of another site.
fn is_arrival(text: &str) -> bool {
    let path = text.strip_suffix(BELOW).unwrap_or(text);
    let path = match path.strip_prefix("https://") {
        Some(rest) => {
            let (domain, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            if !is_domain(domain) {
                return false;
            }
            path
        }
        None if text == BELOW => return true,
        None if path.is_empty() => return false,
        None => path,
    };
    path.is_empty() || is_path(path)
}

/// Whether what is asked at this path is sent elsewhere by this rule.
fn is_covered(path: &str, rule: &str) -> bool {
    let path = path.strip_suffix(BELOW).unwrap_or(path);
    match rule.strip_suffix(BELOW) {
        Some(above) => path
            .strip_prefix(above)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/')),
        None => path == rule,
    }
}

/// The web server would read more than text in "$" and "\\".
fn is_header_value(text: &str) -> bool {
    (1..=1000).contains(&text.len())
        && text.bytes().all(|b| b == b' ' || b.is_ascii_graphic())
        && !text.contains(['$', '\\'])
        && text.trim() == text
}

/// An address, or a network written by its first one. Not half of the world.
fn is_visitor(text: &str) -> bool {
    let (address, length) = match text.split_once('/') {
        Some((address, length)) => (address, Some(length)),
        None => (text, None),
    };
    let Ok(address) = address.parse::<IpAddr>() else {
        return false;
    };
    let (bits, most, least) = match address {
        IpAddr::V4(four) => (u128::from(u32::from(four)) << 96, 32, 8),
        IpAddr::V6(six) if six.to_ipv4_mapped().is_none() => (u128::from(six), 128, 16),
        IpAddr::V6(_) => return false,
    };
    let Some(length) = length else {
        return address.to_string() == text;
    };
    length.parse::<u32>().is_ok_and(|length| {
        (least..most).contains(&length)
            && bits << length == 0
            && format!("{address}/{length}") == text
    })
}

/// What is called from a host: a page, or a port of another machine. Nothing in it
/// names a person, and nothing in it needs quoting.
fn is_called(text: &str) -> bool {
    let is_machine = |host: &str| is_domain(host) || host.parse::<Ipv4Addr>().is_ok();
    let is_port = |port: &str| number_in(port, 1..=65535).is_some();
    if let Some(rest) = text.strip_prefix("tcp://") {
        return rest
            .split_once(':')
            .is_some_and(|(host, port)| is_machine(host) && is_port(port));
    }
    let Some(rest) = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))
    else {
        return false;
    };
    let (place, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let is_reached = match place.split_once(':') {
        Some((host, port)) => is_machine(host) && is_port(port),
        None => is_machine(place),
    };
    text.len() <= MOST_ADDRESS && is_reached && (path.is_empty() || path == "/" || is_path(path))
}

/// The first and the last number of a range are for no host.
fn in_mesh(address: &Ipv4Addr) -> bool {
    let [first, second, _, last] = address.octets();
    [first, second] == MESH_RANGE && (1..=254).contains(&last)
}

fn is_peer(apps: &Map<String, Value>, host: &str) -> bool {
    apps.get(MESH)
        .is_some_and(|mesh| mesh["peers"][host].is_object())
}

pub(crate) fn not_linked(host: &str) -> String {
    format!("{host} is not linked to this host: nothing to cut")
}

/// Thirty-two bytes in base64, in the one way they are written.
fn is_tunnel_key(text: &str) -> bool {
    let is_digit = |b: u8| b.is_ascii_alphanumeric() || b == b'+' || b == b'/';
    text.len() == 44
        && text.ends_with('=')
        && text.bytes().take(43).all(is_digit)
        && b"AEIMQUYcgkosw048".contains(&text.as_bytes()[42])
}

/// A service of systemd, without its ending.
fn is_unit(text: &str) -> bool {
    text.len() <= MOST_UNIT
        && text.starts_with(|c: char| c.is_ascii_alphanumeric())
        && !text.ends_with(".service")
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.@:-".contains(&b))
}

/// Where a gateway answers: a name or an address, and a port.
fn is_endpoint(text: &str) -> bool {
    is_called(&format!("tcp://{text}"))
}

fn is_linked(text: &str) -> bool {
    is_called(text) && !text.starts_with("tcp://")
}

/// A full name of the DNS, in its plain form.
pub(crate) fn is_domain(text: &str) -> bool {
    let is_label = |label: &str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let is_numeric = |label: &str| label.bytes().all(|b| b.is_ascii_digit());
    text.len() <= 253
        && text.contains('.')
        && text.split('.').all(is_label)
        && !text.rsplit('.').next().is_some_and(is_numeric)
}

/// Short enough to be part of a user name.
pub(crate) fn is_name(name: &str) -> bool {
    name.len() <= 19
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_plain(text: &str) -> bool {
    !text.contains("..")
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c))
}

/// `https://host/owner/name`, without user, query or fragment.
fn is_key(kind: &str, key: &str) -> bool {
    let is_known = |(name, start, length): &(&str, &str, usize)| {
        *name == kind && key.starts_with(start) && (*length == 0 || *length == key.len())
    };
    key.len() <= LONGEST_KEY
        && KEYS.iter().any(is_known)
        && key
            .trim_end_matches('=')
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

/// A repository this host can go and read.
pub(crate) fn is_fetched(source: &str) -> bool {
    source.len() <= 200
        && source
            .strip_prefix("https://")
            .is_some_and(|rest| is_plain(rest) && repository(source).contains('/'))
}

/// The host and the port of a forge, as they are in the address.
fn is_forge(text: &str) -> bool {
    let (host, port) = match text.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (text, None),
    };
    let is_label = |label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    host.split('.').all(is_label) && port.is_none_or(|port| port_of(port).is_some())
}

/// Where the code is, written in one way only: `git@host:owner/name` is the same
/// as `ssh://git@host/owner/name`.
fn address(source: &str) -> Option<String> {
    if source == PUSHED || is_fetched(source) {
        return Some(source.into());
    }
    let address = match source.strip_prefix("git@") {
        Some(rest) => format!("{SSH}{}", rest.replacen(':', "/", 1)),
        None => source.into(),
    };
    let (forge, path) = address.strip_prefix(SSH)?.split_once('/')?;
    let is_right = address.len() <= 200
        && is_forge(forge)
        && is_plain(path)
        && path.split('/').all(|part| !part.is_empty())
        && repository(&address).contains('/');
    is_right.then_some(address)
}

/// The forge of an application read with a key.
fn forge_of(app: &Value) -> Option<&str> {
    let (forge, _) = app["source"].as_str()?.strip_prefix(SSH)?.split_once('/')?;
    Some(forge)
}

fn keyed<'a>(
    apps: &'a mut Map<String, Value>,
    name: &str,
) -> Result<(&'a mut Value, String), String> {
    let app = apps.get_mut(name).ok_or("no application under this name")?;
    let forge = forge_of(app)
        .ok_or("only an application whose source starts with ssh:// is read with a key")?
        .to_string();
    Ok((app, forge))
}

fn is_forge_key(kind: &str, key: &str) -> bool {
    FORGE_KEYS.iter().any(|(name, start, lengths)| {
        *name == kind && key.starts_with(start) && lengths.contains(&key.len())
    }) && key
        .trim_end_matches('=')
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

/// What the host tells of the key it reads a repository with, and of its forge:
/// only public parts, and only in the shape they have.
fn told_reader(name: &str, app: &Value, readers: &Path) -> Option<[String; 2]> {
    let forge = forge_of(app)?;
    let told = |file: String| fs::read_to_string(readers.join(file)).unwrap_or_default();
    let public = told(format!("{name}.pub"));
    let key = match public.split_whitespace().collect::<Vec<_>>()[..] {
        _ if app["unread"] == true => "none".into(),
        [kind, key, ..] if is_key(kind, key) => format!("{kind} {key}"),
        _ => "awaited".into(),
    };
    let seen = told(format!("seen/{name}"));
    let state = match seen.split_whitespace().collect::<Vec<_>>()[..] {
        _ if KNOWN_FORGES.contains(&forge) => "known".into(),
        _ if app["trusted"].is_string() => format!("trusted {}", app["trusted"].as_str()?),
        [from, kind, key] if from == forge && is_forge_key(kind, key) => {
            format!("seen {kind} {key}")
        }
        _ => "unseen".into(),
    };
    Some([
        format!("reader={name} {key}"),
        format!("forge={name} {forge} {state}"),
    ])
}

pub(crate) fn is_branch(branch: &str) -> bool {
    !branch.is_empty() && branch.len() <= 100 && !branch.starts_with(['-', '/']) && is_plain(branch)
}

/// `registry.host/path:tag`: nothing is left to a default.
fn is_image(image: &str) -> bool {
    let Some((path, tag)) = image.rsplit_once(':') else {
        return false;
    };
    let is_part = |part: &str| {
        part.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && part
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
    };
    let is_tag = tag.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    let host = path.split('/').next().unwrap_or("");
    image.len() <= 200
        && is_tag
        && host.contains('.')
        && path.contains('/')
        && !path.contains("..")
        && path.split('/').all(is_part)
}

/// Where the image keeps its data: an absolute directory, not the root.
fn is_directory(path: &str) -> bool {
    path.len() <= 100
        && path.strip_prefix('/').is_some_and(|rest| {
            rest.split('/')
                .all(|part| !part.is_empty() && is_plain(part))
        })
}

/// The name of a service in a Compose file.
pub(crate) fn is_entry(text: &str) -> bool {
    text.len() <= 63
        && text.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// A folder of the repository, which never leads out of it.
/// A folder of a container, and never its root.
fn is_inside(text: &str) -> bool {
    text.strip_prefix('/').is_some_and(is_folder)
}

fn overlaps(one: &str, other: &str) -> bool {
    let holds = |outer: &str, inner: &str| {
        inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    holds(one, other) || holds(other, one)
}

fn is_boxed(app: &Value) -> bool {
    app["kind"] == "dockerfile" || app["kind"] == "image"
}

fn is_folder(text: &str) -> bool {
    text.len() <= 200
        && text.split('/').all(|part| {
            !part.is_empty()
                && !matches!(part, "." | "..")
                && !part.starts_with('-')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

/// What is said of a build, each thing once.
fn recipe(settings: &[&str]) -> Option<Vec<(String, String)>> {
    let mut given: Vec<(String, String)> = Vec::new();
    for setting in settings {
        let (name, value) = setting.split_once('=')?;
        let is_right = match name {
            "folder" | "result" => is_folder(value),
            "script" | "start" => is_command(value),
            "node" => NODES.contains(&value),
            "watch" => value.split(',').count() <= MOST_KEYS && value.split(',').all(is_folder),
            _ => false,
        };
        if !is_right || given.iter().any(|(known, _)| known == name) {
            return None;
        }
        given.push((name.into(), value.into()));
    }
    (!given.is_empty()).then_some(given)
}

/// The SHA-256 of something, in lowercase hexadecimal.
fn is_digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Groups of people, as the sign-in names them. Sorted, so that the same ones are
/// always written the same way.
fn circles(text: &str) -> Option<Vec<String>> {
    let named: Vec<&str> = text.split(',').collect();
    let groups: BTreeSet<String> = named.iter().map(|one| (*one).to_string()).collect();
    (named.len() <= MOST_CIRCLES
        && groups.len() == named.len()
        && named.iter().all(|one| is_script(one)))
    .then(|| groups.into_iter().collect())
}

fn circles_of(app: &Value) -> Vec<String> {
    words_of(&app["among"])
}

/// What is published together bears the same label, here or on other hosts.
fn labels_of(app: &Value) -> Vec<String> {
    words_of(&app["labels"])
}

fn words_of(list: &Value) -> Vec<String> {
    let words = list.as_array().into_iter().flatten();
    words
        .filter_map(|one| one.as_str().map(String::from))
        .collect()
}

/// From five minutes to ninety days: 15m, 24h, 7d.
fn is_span(text: &str) -> bool {
    let minutes = match text.split_at_checked(text.len().saturating_sub(1)) {
        Some((count, "m")) => number_in(count, 5..=1440),
        Some((count, "h")) => number_in(count, 1..=720).map(|hours| hours * 60),
        Some((count, "d")) => number_in(count, 1..=90).map(|days| days * 1440),
        _ => None,
    };
    minutes.is_some()
}

/// The name of a script that is only ever given to npm, pnpm or yarn.
pub(crate) fn is_command(text: &str) -> bool {
    text.len() <= 60
        && text.starts_with(|c: char| c.is_ascii_alphanumeric())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":._-".contains(&b))
}

/// The name of a script, which is also part of the name of a unit.
pub(crate) fn is_script(text: &str) -> bool {
    text.len() <= 40
        && text.starts_with(|c: char| c.is_ascii_lowercase())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The folder to keep, if one is given. `None` when it is not acceptable.
const MEMORY: &str = "memory=";
/// In MiB. Without one of them, a container is given 512.
const MEMORIES: [u16; 3] = [1024, 2048, 4096];

/// The memory asked for, said last, apart from what comes before it.
fn sized<'a>(words: &'a [&'a str]) -> Option<(&'a [&'a str], Option<u16>)> {
    let Some((last, before)) = words.split_last() else {
        return Some((words, None));
    };
    let Some(size) = last.strip_prefix(MEMORY) else {
        return Some((words, None));
    };
    let memory = MEMORIES.into_iter().find(|one| one.to_string() == size)?;
    Some((before, Some(memory)))
}

fn kept(words: &[&str]) -> Option<Option<String>> {
    match words {
        [] => Some(None),
        [path] if is_directory(path) => Some(Some((*path).into())),
        _ => None,
    }
}

pub(crate) fn port_of(text: &str) -> Option<u16> {
    text.parse()
        .ok()
        .filter(|port: &u16| *port > 0 && port.to_string() == text)
}

/// `owner/name`, as the forge sends it.
/// What the application is called after: its repository, or itself.
fn named(source: &str, name: &str) -> String {
    match source {
        PUSHED => format!("{PUSHED}/{name}"),
        _ => repository(source).into(),
    }
}

fn repository(source: &str) -> &str {
    let path = source
        .strip_prefix("https://")
        .or_else(|| source.strip_prefix(SSH))
        .and_then(|rest| rest.split_once('/'))
        .map_or("", |(_, path)| path);
    let path = path.trim_end_matches('/');
    path.strip_suffix(".git").unwrap_or(path)
}

impl Change {
    /// The words after `create`, or `remove`.
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["remove", name] if is_name(name) => Some(Self::Remove((*name).into())),
            ["together", name, "+", rest @ ..] if is_name(name) => Self::together(name, rest),
            ["create", "database", name] if is_name(name) => Some(Self::Database((*name).into())),
            ["create", "database", name, MARIADB]
                if is_name(name) && !MARIADB_OWN.contains(name) =>
            {
                Some(Self::MariaDb((*name).into()))
            }
            ["create", "group", name] if is_name(name) => Some(Self::Group((*name).into())),
            ["create", "watch", name, address] if is_name(name) && is_called(address) => {
                Some(Self::Watch {
                    name: (*name).into(),
                    address: (*address).into(),
                })
            }
            ["create", "signal", name, every, digest]
                if is_name(name) && is_span(every) && is_digest(digest) =>
            {
                Some(Self::Signal {
                    name: (*name).into(),
                    every: (*every).into(),
                    digest: (*digest).into(),
                })
            }
            ["create", "unit", name, unit] if is_name(name) && is_unit(unit) => Some(Self::Unit {
                name: (*name).into(),
                unit: (*unit).into(),
            }),
            ["create", "device", name, key] if is_name(name) && is_tunnel_key(key) => {
                Some(Self::Device {
                    name: (*name).into(),
                    key: (*key).into(),
                })
            }
            ["create", "relay", name, domain, device, how @ ("http" | "https")]
                if is_name(name) && is_domain(domain) && is_name(device) =>
            {
                Some(Self::Relay {
                    name: (*name).into(),
                    domain: (*domain).into(),
                    device: (*device).into(),
                    is_secure: *how == "https",
                })
            }
            ["create", "uplink", name, endpoint, key, address]
                if is_name(name) && is_endpoint(endpoint) && is_tunnel_key(key) =>
            {
                Some(Self::Uplink {
                    name: (*name).into(),
                    endpoint: (*endpoint).into(),
                    key: (*key).into(),
                    address: address.parse().ok().filter(Ipv4Addr::is_private)?,
                })
            }
            ["create", "portal", name] if is_name(name) => Some(Self::Portal((*name).into())),
            ["create", "link", name, address] if is_name(name) && is_linked(address) => {
                Some(Self::Link {
                    name: (*name).into(),
                    address: (*address).into(),
                    groups: Vec::new(),
                })
            }
            ["create", "link", name, address, "for", groups]
                if is_name(name) && is_linked(address) =>
            {
                Some(Self::Link {
                    name: (*name).into(),
                    address: (*address).into(),
                    groups: circles(groups)?,
                })
            }
            ["create", "status", name] if is_name(name) => Some(Self::StatusPage((*name).into())),
            [word @ ("announce" | "withdraw"), page, name] if is_name(page) && is_name(name) => {
                Some(Self::Announce {
                    page: (*page).into(),
                    name: (*name).into(),
                    is_shown: *word == "announce",
                })
            }
            [word @ ("share" | "unshare"), group, name] if is_name(group) && is_name(name) => {
                Some(Self::Share {
                    group: (*group).into(),
                    name: (*name).into(),
                    is_shared: *word == "share",
                })
            }
            ["update", name] if is_name(name) => Some(Self::Update((*name).into())),
            ["route", name, domain, reach @ ("private" | "public")]
                if is_name(name) && is_domain(domain) =>
            {
                Some(Self::Route {
                    name: (*name).into(),
                    domain: (*domain).into(),
                    is_public: *reach == "public",
                })
            }
            ["unroute", name] if is_name(name) => Some(Self::Unroute {
                name: (*name).into(),
                is_unrouted: true,
            }),
            ["route", name, USUAL_ADDRESS] if is_name(name) => Some(Self::Unroute {
                name: (*name).into(),
                is_unrouted: false,
            }),
            [word @ ("redirect" | "unredirect"), name, domain]
                if is_name(name) && is_domain(domain) =>
            {
                Some(Self::Redirect {
                    name: (*name).into(),
                    domain: (*domain).into(),
                    is_sent: *word == "redirect",
                })
            }
            [word @ ("join" | "leave"), name] if is_name(name) => Some(Self::Join {
                name: (*name).into(),
                is_joined: *word == "join",
                groups: Vec::new(),
            }),
            ["join", name, "for", groups] if is_name(name) => Some(Self::Join {
                name: (*name).into(),
                is_joined: true,
                groups: circles(groups)?,
            }),
            ["schedule", name, script, pace]
                if is_name(name) && is_script(script) && PACES.contains(pace) =>
            {
                Some(Self::Schedule {
                    name: (*name).into(),
                    script: (*script).into(),
                    pace: Some((*pace).into()),
                })
            }
            [word @ ("suspend" | "resume"), name, script] if is_name(name) && is_script(script) => {
                Some(Self::Suspend {
                    name: (*name).into(),
                    script: (*script).into(),
                    is_suspended: *word == "suspend",
                })
            }
            ["unschedule", name, script] if is_name(name) && is_script(script) => {
                Some(Self::Schedule {
                    name: (*name).into(),
                    script: (*script).into(),
                    pace: None,
                })
            }
            ["key", name, label, kind, key]
                if is_name(name) && is_script(label) && is_key(kind, key) =>
            {
                Some(Self::Key {
                    name: (*name).into(),
                    label: (*label).into(),
                    key: Some(format!("{kind} {key}")),
                })
            }
            ["unkey", name, label] if is_name(name) && is_script(label) => Some(Self::Key {
                name: (*name).into(),
                label: (*label).into(),
                key: None,
            }),
            ["recipe", name, "usual"] if is_name(name) => Some(Self::Recipe {
                name: (*name).into(),
                given: Vec::new(),
            }),
            ["recipe", name, settings @ ..] if is_name(name) => Some(Self::Recipe {
                name: (*name).into(),
                given: recipe(settings)?,
            }),
            ["hook", name, label, digest]
                if is_name(name) && is_script(label) && is_digest(digest) =>
            {
                Some(Self::Hook {
                    name: (*name).into(),
                    label: (*label).into(),
                    digest: Some((*digest).into()),
                })
            }
            ["unhook", name, label] if is_name(name) && is_script(label) => Some(Self::Hook {
                name: (*name).into(),
                label: (*label).into(),
                digest: None,
            }),
            ["create", MESH, address] => address.parse().ok().filter(in_mesh).map(Self::Mesh),
            ["peer", host, key, address, endpoint]
                if is_name(host)
                    && is_tunnel_key(key)
                    && (*endpoint == "-" || is_endpoint(endpoint)) =>
            {
                Some(Self::Peer {
                    host: (*host).into(),
                    key: (*key).into(),
                    address: address.parse().ok().filter(in_mesh)?,
                    endpoint: (*endpoint != "-").then(|| (*endpoint).into()),
                })
            }
            ["part", host] if is_name(host) => Some(Self::Part((*host).into())),
            [verb @ ("serve" | "unserve"), name, host] if is_name(name) && is_name(host) => {
                Some(Self::Serve {
                    name: (*name).into(),
                    host: (*host).into(),
                    is_served: *verb == "serve",
                })
            }
            ["reach", name, variable, service, host, port]
                if is_name(name) && is_variable(variable) && is_name(service) && is_name(host) =>
            {
                Some(Self::Reach {
                    name: (*name).into(),
                    variable: (*variable).into(),
                    place: Some((
                        (*service).into(),
                        (*host).into(),
                        number_in(port, 1024..=65535)?,
                    )),
                })
            }
            ["unreach", name, variable] if is_name(name) && is_variable(variable) => {
                Some(Self::Reach {
                    name: (*name).into(),
                    variable: (*variable).into(),
                    place: None,
                })
            }
            ["borrow", name, owner, names] if is_name(name) && is_name(owner) && name != owner => {
                Some(Self::Borrow {
                    name: (*name).into(),
                    owner: (*owner).into(),
                    names: borrowed(names)?,
                })
            }
            ["unborrow", name, owner] if is_name(name) && is_name(owner) => Some(Self::Borrow {
                name: (*name).into(),
                owner: (*owner).into(),
                names: Vec::new(),
            }),
            [verb @ ("protect" | "unprotect"), name] if is_name(name) => Some(Self::Protect {
                name: (*name).into(),
                is_protected: *verb == "protect",
            }),
            ["label", name, "none"] if is_name(name) => Some(Self::Label {
                name: (*name).into(),
                labels: Vec::new(),
            }),
            ["label", name, labels] if is_name(name) => Some(Self::Label {
                name: (*name).into(),
                labels: circles(labels)?,
            }),
            ["attach", name, database] if is_name(name) && is_name(database) => {
                Some(Self::Attach {
                    name: (*name).into(),
                    database: Some((*database).into()),
                })
            }
            ["detach", name] if is_name(name) => Some(Self::Attach {
                name: (*name).into(),
                database: None,
            }),
            ["mount", name, owner, folder]
                if is_name(name) && is_name(owner) && name != owner && is_inside(folder) =>
            {
                Some(Self::Mount {
                    name: (*name).into(),
                    owner: (*owner).into(),
                    folder: Some((*folder).into()),
                })
            }
            ["unmount", name, owner] if is_name(name) && is_name(owner) => Some(Self::Mount {
                name: (*name).into(),
                owner: (*owner).into(),
                folder: None,
            }),
            ["sleep", name, "off"] if is_name(name) => Some(Self::Sleep {
                name: (*name).into(),
                minutes: None,
            }),
            ["sleep", name, minutes] if is_name(name) => Some(Self::Sleep {
                name: (*name).into(),
                minutes: Some(number_in(minutes, NAPS)?),
            }),
            ["proxy", name, "none"] if is_name(name) => Some(Self::Proxy {
                name: (*name).into(),
                bounds: None,
            }),
            ["proxy", name, body, delay] if is_name(name) => Some(Self::Proxy {
                name: (*name).into(),
                bounds: Some((number_in(body, BODIES)?, number_in(delay, DELAYS)?)),
            }),
            ["header", name, header, value @ ..]
                if is_name(name) && is_header(header) && is_header_value(&value.join(" ")) =>
            {
                Some(Self::Header {
                    name: (*name).into(),
                    header: (*header).into(),
                    value: Some(value.join(" ")),
                })
            }
            ["unheader", name, header] if is_name(name) && is_header(header) => {
                Some(Self::Header {
                    name: (*name).into(),
                    header: (*header).into(),
                    value: None,
                })
            }
            ["before", name, "none"] if is_name(name) => Some(Self::Before {
                name: (*name).into(),
                script: None,
            }),
            ["before", name, script] if is_name(name) && is_script(script) => Some(Self::Before {
                name: (*name).into(),
                script: Some((*script).into()),
            }),
            ["after", name, "none"] if is_name(name) => Some(Self::After {
                name: (*name).into(),
                script: None,
            }),
            ["after", name, script] if is_name(name) && is_script(script) => Some(Self::After {
                name: (*name).into(),
                script: Some((*script).into()),
            }),
            ["previews", name, word @ ("on" | "off")] if is_name(name) => Some(Self::Previews {
                name: (*name).into(),
                is_on: *word == "on",
            }),
            ["stages", name, "off"] if is_name(name) => Some(Self::Stages {
                name: (*name).into(),
                plan: None,
            }),
            ["stages", name, steps, pace] if is_name(name) => Some(Self::Stages {
                name: (*name).into(),
                plan: Some(Plan::parse(steps, pace)?),
            }),
            ["pages", name, "off"] if is_name(name) => Some(Self::Pages {
                name: (*name).into(),
                minutes: None,
            }),
            ["pages", name, minutes] if is_name(name) => Some(Self::Pages {
                name: (*name).into(),
                minutes: Some(minutes_of(minutes)?),
            }),
            ["copies", name, "off"] if is_name(name) => Some(Self::Copies {
                name: (*name).into(),
                kept: None,
            }),
            ["copies", name, seconds, paths @ ..] if is_name(name) => Some(Self::Copies {
                name: (*name).into(),
                kept: Some(Kept::parse(seconds, paths)?),
            }),
            ["images", name, "off"] if is_name(name) => Some(Self::Images {
                name: (*name).into(),
                sizes: None,
            }),
            ["images", name, widths, qualities, origins @ ..] if is_name(name) => {
                Some(Self::Images {
                    name: (*name).into(),
                    sizes: Some(Sizes::parse(widths, qualities, origins)?),
                })
            }
            [word @ ("follow" | "hold"), name] if is_name(name) => Some(Self::Follow {
                name: (*name).into(),
                is_followed: *word == "follow",
            }),
            ["maintain", name, "off"] if is_name(name) => Some(Self::Maintain {
                name: (*name).into(),
                notice: None,
            }),
            ["maintain", name, "on", notice @ ..]
                if is_name(name) && (notice.is_empty() || is_reason(notice)) =>
            {
                Some(Self::Maintain {
                    name: (*name).into(),
                    notice: Some(notice.join(" ")),
                })
            }
            ["forward", name, from, to, word @ ("permanent" | "temporary")]
                if is_name(name)
                    && is_moved(from)
                    && is_arrival(to)
                    && (from.ends_with(BELOW) || !to.ends_with(BELOW)) =>
            {
                Some(Self::Forward {
                    name: (*name).into(),
                    from: (*from).into(),
                    to: Some(((*to).into(), *word == "permanent")),
                })
            }
            ["unforward", name, from] if is_name(name) && is_moved(from) => Some(Self::Forward {
                name: (*name).into(),
                from: (*from).into(),
                to: None,
            }),
            ["audience", name, word @ ("on" | "off")] if is_name(name) => Some(Self::Audience {
                name: (*name).into(),
                is_followed: *word == "on",
            }),
            ["welcome", name, path] if is_name(name) && is_path(path) && *path != "/" => {
                Some(Self::Admit {
                    name: (*name).into(),
                    path: Some((*path).into()),
                })
            }
            ["unwelcome", name] if is_name(name) => Some(Self::Admit {
                name: (*name).into(),
                path: None,
            }),
            ["scrape", name, path] if is_name(name) && is_path(path) && *path != "/" => {
                Some(Self::Scrape {
                    name: (*name).into(),
                    path: Some((*path).into()),
                })
            }
            ["indicate", name, label, path, field, key @ ..]
                if is_name(name) && is_name(label) && is_path(path) && is_field(field) =>
            {
                let key = match key {
                    [] => None,
                    [header, variable] if is_plain_header(header) && is_variable(variable) => {
                        Some(((*header).into(), (*variable).into()))
                    }
                    _ => return None,
                };
                let (path, field) = ((*path).into(), (*field).into());
                Some(Self::Indicate {
                    name: (*name).into(),
                    label: (*label).into(),
                    figure: Some(Figure { path, field, key }),
                })
            }
            ["unindicate", name, label] if is_name(name) && is_name(label) => {
                Some(Self::Indicate {
                    name: (*name).into(),
                    label: (*label).into(),
                    figure: None,
                })
            }
            ["rule", name, label, words @ ..]
                if is_name(name) && is_name(label) && is_rule(words) =>
            {
                Some(Self::Rule {
                    name: (*name).into(),
                    label: (*label).into(),
                    rule: Some(words.join(" ")),
                })
            }
            ["unrule", name, label] if is_name(name) && is_name(label) => Some(Self::Rule {
                name: (*name).into(),
                label: (*label).into(),
                rule: None,
            }),
            ["unscrape", name] if is_name(name) => Some(Self::Scrape {
                name: (*name).into(),
                path: None,
            }),
            ["connect", name, share, folder]
                if is_name(name) && is_name(share) && is_inside(folder) =>
            {
                Some(Self::Connect {
                    name: (*name).into(),
                    share: (*share).into(),
                    folder: Some((*folder).into()),
                })
            }
            ["disconnect", name, share] if is_name(name) && is_name(share) => Some(Self::Connect {
                name: (*name).into(),
                share: (*share).into(),
                folder: None,
            }),
            ["uncache", name, path] if is_name(name) && is_moved(path) => Some(Self::Cache {
                name: (*name).into(),
                path: (*path).into(),
                seconds: None,
            }),
            ["cache", name, path, delay] if is_name(name) && is_moved(path) => Some(Self::Cache {
                name: (*name).into(),
                path: (*path).into(),
                seconds: Some(delay.parse().ok().filter(|number: &u32| {
                    (1..=MOST_CACHED_SECONDS).contains(number) && number.to_string() == *delay
                })?),
            }),
            ["unpath", name, path] if is_name(name) && is_answered(path) => Some(Self::Path {
                name: (*name).into(),
                path: (*path).into(),
                answer: None,
            }),
            ["path", name, path, target, words @ ..]
                if is_name(name) && is_answered(path) && is_name(target) && name != target =>
            {
                let (is_stripped, is_opened) = match words {
                    [] => (false, false),
                    ["strip"] => (true, false),
                    ["public"] => (false, true),
                    ["strip", "public"] => (true, true),
                    _ => return None,
                };
                Some(Self::Path {
                    name: (*name).into(),
                    path: (*path).into(),
                    answer: Some(Answer {
                        target: (*target).into(),
                        is_stripped,
                        is_opened,
                    }),
                })
            }
            ["purge", name] if is_name(name) => Some(Self::Purge((*name).into())),
            ["reader", name, word @ ("new" | "none")] if is_name(name) => Some(Self::Reader {
                name: (*name).into(),
                is_made: *word == "new",
            }),
            ["trust", name, kind, key] if is_name(name) && is_forge_key(kind, key) => {
                Some(Self::Trust {
                    name: (*name).into(),
                    key: Some(format!("{kind} {key}")),
                })
            }
            ["distrust", name] if is_name(name) => Some(Self::Trust {
                name: (*name).into(),
                key: None,
            }),
            ["vouch", name, word @ ("on" | "off")] if is_name(name) => Some(Self::Vouch {
                name: (*name).into(),
                is_asked: *word == "on",
            }),
            ["measure", name, word @ ("on" | "off")] if is_name(name) => Some(Self::Measure {
                name: (*name).into(),
                is_measured: *word == "on",
            }),
            ["limit", name, "none"] if is_name(name) => Some(Self::Limit {
                name: (*name).into(),
                rate: None,
            }),
            ["limit", name, rate] if is_name(name) => Some(Self::Limit {
                name: (*name).into(),
                rate: Some(rate.parse().ok().filter(|number: &u32| {
                    (1..=MOST_REQUESTS).contains(number) && number.to_string() == *rate
                })?),
            }),
            [word @ ("refuse" | "admit"), name, address]
                if is_name(name) && is_visitor(address) =>
            {
                Some(Self::Visitor {
                    name: (*name).into(),
                    address: (*address).into(),
                    is_refused: *word == "refuse",
                })
            }
            [word @ ("open" | "close"), port] => port_of(port).map(|number| Self::Port {
                number,
                is_open: *word == "open",
            }),
            ["warn", rule, word @ ("on" | "off")] if USUAL.contains(rule) => Some(Self::Warn {
                rule: (*rule).into(),
                is_on: *word == "on",
            }),
            ["use", role, tool] if is_brick(role, tool) => Some(Self::Use {
                role: (*role).into(),
                tool: (*tool).into(),
            }),
            ["create", "image", name, image, port, data @ ..]
                if is_name(name) && is_image(image) =>
            {
                let (data, memory) = sized(data)?;
                Some(Self::Image {
                    name: (*name).into(),
                    image: (*image).into(),
                    port: port_of(port)?,
                    data: kept(data)?,
                    memory,
                })
            }
            ["create", "compose", name, source, branch, entry, port]
                if is_name(name) && is_branch(branch) && is_entry(entry) =>
            {
                Some(Self::Compose {
                    name: (*name).into(),
                    source: address(source)?,
                    branch: (*branch).into(),
                    entry: (*entry).into(),
                    port: port_of(port)?,
                })
            }
            ["create", "dockerfile", name, source, branch, port, data @ ..]
                if is_name(name) && is_branch(branch) =>
            {
                Some(Self::Dockerfile {
                    name: (*name).into(),
                    source: address(source)?,
                    branch: (*branch).into(),
                    port: port_of(port)?,
                    data: kept(data)?,
                })
            }
            ["create", kind, name, source, branch, options @ ..]
                if is_name(name) && is_branch(branch) =>
            {
                let kind = match *kind {
                    "site" => Kind::Site,
                    "node" => Kind::Node,
                    _ => return None,
                };
                let known = |option: &&str| matches!(*option, "database" | "cache");
                if !options.iter().all(known) || (kind == Kind::Site && !options.is_empty()) {
                    return None;
                }
                Some(Self::Application {
                    kind,
                    name: (*name).into(),
                    source: address(source)?,
                    branch: (*branch).into(),
                    database: options.contains(&"database"),
                    cache: options.contains(&"cache"),
                })
            }
            _ => None,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Application { name, .. }
            | Self::Dockerfile { name, .. }
            | Self::Compose { name, .. }
            | Self::Image { name, .. }
            | Self::Use { role: name, .. }
            | Self::Route { name, .. }
            | Self::Unroute { name, .. }
            | Self::Redirect { name, .. }
            | Self::Join { name, .. }
            | Self::Share { name, .. }
            | Self::Announce { name, .. }
            | Self::Limit { name, .. }
            | Self::Measure { name, .. }
            | Self::Audience { name, .. }
            | Self::Vouch { name, .. }
            | Self::Reader { name, .. }
            | Self::Trust { name, .. }
            | Self::Cache { name, .. }
            | Self::Path { name, .. }
            | Self::Purge(name)
            | Self::Connect { name, .. }
            | Self::Scrape { name, .. }
            | Self::Admit { name, .. }
            | Self::Rule { name, .. }
            | Self::Indicate { name, .. }
            | Self::Forward { name, .. }
            | Self::Before { name, .. }
            | Self::After { name, .. }
            | Self::Proxy { name, .. }
            | Self::Key { name, .. }
            | Self::Sleep { name, .. }
            | Self::Attach { name, .. }
            | Self::Mount { name, .. }
            | Self::Hook { name, .. }
            | Self::Label { name, .. }
            | Self::Protect { name, .. }
            | Self::Borrow { name, .. }
            | Self::Serve { name, .. }
            | Self::Reach { name, .. }
            | Self::Recipe { name, .. }
            | Self::Header { name, .. }
            | Self::Maintain { name, .. }
            | Self::Follow { name, .. }
            | Self::Previews { name, .. }
            | Self::Stages { name, .. }
            | Self::Pages { name, .. }
            | Self::Images { name, .. }
            | Self::Copies { name, .. }
            | Self::Schedule { name, .. }
            | Self::Suspend { name, .. }
            | Self::Visitor { name, .. }
            | Self::Database(name)
            | Self::MariaDb(name)
            | Self::Group(name)
            | Self::StatusPage(name)
            | Self::Watch { name, .. }
            | Self::Signal { name, .. }
            | Self::Unit { name, .. }
            | Self::Device { name, .. }
            | Self::Relay { name, .. }
            | Self::Uplink { name, .. }
            | Self::Portal(name)
            | Self::Link { name, .. }
            | Self::Update(name)
            | Self::Together { name, .. }
            | Self::Remove(name) => name,
            Self::Port { .. } => FIREWALL,
            Self::Warn { .. } => ALERTS,
            Self::Mesh(_) | Self::Peer { .. } | Self::Part(_) => MESH,
        }
    }

    /// All about the same application, and at most one thing made beside it. Only
    /// what sets one up is taken: nothing here opens, shares or removes.
    fn together(name: &str, words: &[&str]) -> Option<Self> {
        let changes: Option<Vec<Self>> =
            words.split(|word| *word == "+").map(Self::parse).collect();
        let changes = changes.filter(|all| (1..=CREATED_TOGETHER).contains(&all.len()))?;
        let (own, beside): (Vec<&Self>, Vec<&Self>) =
            changes.iter().partition(|change| change.name() == name);
        let is_setting = own.iter().all(|change| {
            matches!(
                change,
                Self::Application { .. }
                    | Self::Dockerfile { .. }
                    | Self::Compose { .. }
                    | Self::Image { .. }
                    | Self::Unroute {
                        is_unrouted: true,
                        ..
                    }
                    | Self::Recipe { .. }
                    | Self::Before { .. }
                    | Self::After { .. }
                    | Self::Schedule { .. }
                    | Self::Sleep { .. }
                    | Self::Join {
                        is_joined: true,
                        ..
                    }
                    | Self::Vouch { is_asked: true, .. }
                    | Self::Visitor {
                        is_refused: true,
                        ..
                    }
                    | Self::Limit { .. }
                    | Self::Proxy { .. }
                    | Self::Header { .. }
                    | Self::Forward { .. }
                    | Self::Cache { .. }
                    | Self::Suspend { .. }
                    | Self::Previews { .. }
                    | Self::Stages { .. }
                    | Self::Pages { .. }
                    | Self::Copies { .. }
                    | Self::Images { .. }
                    | Self::Scrape { .. }
                    | Self::Rule { .. }
                    | Self::Attach {
                        database: Some(_),
                        ..
                    }
            )
        });
        let bases: Vec<&str> = beside.iter().map(|change| change.name()).collect();
        let is_base = beside.len() <= 1
            && beside
                .iter()
                .all(|change| matches!(change, Self::Database(_) | Self::MariaDb(_)));
        let lent: Vec<&str> = own.iter().filter_map(|change| change.lender()).collect();
        (is_setting && is_base && lent == bases).then(|| Self::Together {
            name: name.into(),
            changes,
        })
    }

    /// Whether there is one more application once it is applied.
    pub fn is_creation(&self) -> bool {
        match self {
            Self::Application { .. }
            | Self::Dockerfile { .. }
            | Self::Compose { .. }
            | Self::Image { .. } => true,
            Self::Together { changes, .. } => changes.iter().any(Self::is_creation),
            _ => false,
        }
    }

    /// What else is given away by this change: it takes the same right.
    pub fn lender(&self) -> Option<&str> {
        match self {
            Self::Together { changes, .. } => changes.iter().find_map(Self::lender),
            Self::Share { group, .. } => Some(group),
            Self::Borrow { owner, names, .. } if !names.is_empty() => Some(owner),
            Self::Announce { page, .. } => Some(page),
            Self::Attach { database, .. } => database.as_deref(),
            Self::Path { answer, .. } => answer.as_ref().map(|one| one.target.as_str()),
            Self::Connect {
                share,
                folder: Some(_),
                ..
            } => Some(share),
            Self::Mount {
                owner,
                folder: Some(_),
                ..
            } => Some(owner),
            _ => None,
        }
    }

    fn source(&self) -> Option<&str> {
        match self {
            Self::Application { source, .. }
            | Self::Dockerfile { source, .. }
            | Self::Compose { source, .. } => Some(source),
            _ => None,
        }
    }

    /// Write the change into the declarations file, atomically.
    pub(crate) fn write(&self, file: &Path, allowed: &Allowed) -> Result<String, String> {
        let mut apps = read(file)?;
        if let Self::Part(host) = self {
            if !is_peer(&apps, host) {
                return Ok(not_linked(host));
            }
        }
        self.apply(&mut apps, allowed)?;
        if let Some(reason) = unfit(&apps).or_else(|| astray(&apps)) {
            return Err(reason.into());
        }
        if let Some(reason) = out_of_sight(&apps) {
            return Err(reason);
        }
        let text = format!("{}\n", json!({ "apps": apps }));
        let next = file.with_extension("next");
        fs::write(&next, text)
            .and_then(|()| fs::rename(&next, file))
            .map_err(|e| format!("declarations not written: {e}"))?;
        Ok(format!("{self}: recorded, the system is applying it"))
    }

    fn apply(&self, apps: &mut Map<String, Value>, allowed: &Allowed) -> Result<(), String> {
        if self.source() == Some(PUSHED) && !allowed.can_push {
            return Err("nothing can be pushed to this host".into());
        }
        if self.source().is_some_and(|source| source.starts_with(SSH)) && allowed.readers.is_none()
        {
            return Err("this host makes no key to read a repository with".into());
        }
        match self {
            Self::Together { changes, .. } => {
                for change in changes {
                    change.apply(apps, allowed)?;
                }
            }
            Self::Peer {
                host,
                key,
                address,
                endpoint,
            } => {
                let mesh = apps
                    .get_mut(MESH)
                    .filter(|app| app["kind"] == MESH)
                    .ok_or(NO_MESH)?;
                let address = address.to_string();
                let mut peers = mesh["peers"].as_object().cloned().unwrap_or_default();
                peers.remove(host);
                let is_taken = |peer: &Value| peer["address"] == address || peer["key"] == *key;
                if mesh["address"] == address || peers.values().any(is_taken) {
                    return Err("another host already has this address or this key".into());
                }
                peers.insert(
                    host.clone(),
                    json!({ "key": key, "address": address, "endpoint": endpoint }),
                );
                mesh["peers"] = peers.into();
            }
            Self::Part(host) => {
                if let Some(peers) = apps
                    .get_mut(MESH)
                    .and_then(|mesh| mesh["peers"].as_object_mut())
                {
                    peers.remove(host);
                }
                for app in apps.values_mut() {
                    if let Some(hosts) = app.get_mut("serves").and_then(Value::as_array_mut) {
                        hosts.retain(|one| one != host);
                    }
                    if let Some(places) = app.get_mut("reaches").and_then(Value::as_object_mut) {
                        places.retain(|_, place| place["host"] != *host);
                    }
                }
            }
            Self::Serve {
                name,
                host,
                is_served,
            } => {
                if *is_served && !is_peer(apps, host) {
                    return Err("this host is not linked to that one".into());
                }
                let app = apps
                    .get_mut(name)
                    .filter(|app| {
                        let kind = app["kind"].as_str();
                        kind.is_some_and(|kind| kind != "site" && CONFIGURED.contains(&kind))
                    })
                    .ok_or("no application under this name answers by itself")?;
                let mut hosts = app["serves"].as_array().cloned().unwrap_or_default();
                let before = hosts.len();
                hosts.retain(|one| one != host);
                if (hosts.len() < before) == *is_served {
                    return Err("this is already so".into());
                }
                hosts.extend(is_served.then(|| json!(host)));
                app["serves"] = hosts.into();
            }
            Self::Reach {
                name,
                variable,
                place,
            } => {
                if let Some((_, host, _)) = place {
                    if !is_peer(apps, host) {
                        return Err("this host is not linked to that one".into());
                    }
                }
                let app = apps
                    .get_mut(name)
                    .filter(|app| {
                        let kind = app["kind"].as_str();
                        kind.is_some_and(|kind| kind != "site" && CONFIGURED.contains(&kind))
                    })
                    .ok_or("no application under this name runs here")?;
                let mut places = app["reaches"].as_object().cloned().unwrap_or_default();
                let before = places.remove(variable);
                if let Some((service, host, port)) = place {
                    let given = app["borrowed"].as_object();
                    let mut given = given.into_iter().flat_map(Map::values);
                    if given.any(|names| names[variable].is_string()) {
                        return Err("another application already gives this name".into());
                    }
                    if places.len() == MOST_REACHED {
                        return Err("this application already calls too many others".into());
                    }
                    places.insert(
                        variable.clone(),
                        json!({ "service": service, "host": host, "port": port }),
                    );
                }
                if before.as_ref() == places.get(variable) {
                    return Err("this is already so".into());
                }
                app["reaches"] = places.into();
            }
            Self::Borrow { name, owner, names } => {
                let takes = |app: &Value| {
                    let kind = app["kind"].as_str();
                    kind.is_some_and(|kind| CONFIGURED.contains(&kind))
                };
                if !names.is_empty() && !apps.get(owner).is_some_and(takes) {
                    return Err("no application under this name has variables to give".into());
                }
                let app = apps
                    .get_mut(name)
                    .filter(|app| takes(app))
                    .ok_or("no application under this name takes variables")?;
                if app["kind"] == "site" && names.iter().any(|(_, to)| !is_public(to)) {
                    return Err("a static site is only given names that say they are public".into());
                }
                if names.iter().any(|(_, to)| app["reaches"][to].is_object()) {
                    return Err("another application already gives this name".into());
                }
                let mut owners = app["borrowed"].as_object().cloned().unwrap_or_default();
                let before = owners.remove(owner);
                if !names.is_empty() {
                    let others = owners.values().filter_map(Value::as_object);
                    if others
                        .flatten()
                        .any(|(to, _)| names.iter().any(|(_, one)| one == to))
                    {
                        return Err("another application already gives this name".into());
                    }
                    let given: Map<String, Value> = names
                        .iter()
                        .map(|(from, to)| (to.clone(), json!(from)))
                        .collect();
                    owners.insert(owner.clone(), given.into());
                }
                if before.as_ref() == owners.get(owner) {
                    return Err("this is already so".into());
                }
                app["borrowed"] = owners.into();
            }
            Self::Protect { name, is_protected } => {
                let app = apps
                    .get_mut(name)
                    .ok_or("nothing declared under this name")?;
                if (app["protected"] == true) == *is_protected {
                    return Err("this is already so".into());
                }
                app["protected"] = json!(is_protected);
            }
            Self::Remove(name) => {
                if apps.get(name).is_some_and(|app| app["protected"] == true) {
                    return Err(PROTECTED.into());
                }
                if name == SIGNIN && apps.values().any(|app| app["signin"] == true) {
                    return Err("applications still ask for this sign-in".into());
                }
                if apps.values().any(|app| app["device"] == name.as_str()) {
                    return Err("public addresses are still served by this device".into());
                }
                let peers = apps.get(name).and_then(|app| app["peers"].as_object());
                if peers.is_some_and(|peers| !peers.is_empty()) {
                    return Err("other hosts are still linked to this one".into());
                }
                if name == NETWORK && apps.values().any(|app| app["kind"] == DEVICE) {
                    return Err("devices still come in by this network".into());
                }
                if apps.values().any(|app| groups_of(app).contains(name)) {
                    return Err("applications still take the variables of this group".into());
                }
                if apps.values().any(|app| app["borrowed"][name].is_object()) {
                    return Err("applications still take variables of this one".into());
                }
                if apps.values().any(|app| app["attached"] == name.as_str()) {
                    return Err("applications still use this database".into());
                }
                if apps.values().any(|app| app["mounted"][name].is_string()) {
                    return Err("applications still read the files of this one".into());
                }
                if apps.values().any(|app| leads_to(app, name)) {
                    return Err("a path of another application still leads to this one".into());
                }
                apps.remove(name)
                    .ok_or("nothing declared under this name")?;
                for page in apps.values_mut() {
                    let shown = page.get_mut("shown").and_then(Value::as_array_mut);
                    if let Some(shown) = shown {
                        shown.retain(|one| one != name);
                    }
                }
            }
            Self::Update(name) => {
                let app = apps
                    .get_mut(name)
                    .filter(|app| app["kind"] == "image")
                    .ok_or("no image declared under this name")?;
                app["asked"] = json!(app["asked"].as_u64().unwrap_or(0) + 1);
            }
            Self::Route {
                name,
                domain,
                is_public,
            } => {
                if *is_public && !allowed.is_public {
                    return Err("this host lets nothing be made public from here".into());
                }
                let is_taken = |(other, app): (&String, &Value)| {
                    (other != name && app["domain"].as_str() == Some(domain))
                        || redirects(app).any(|one| one == domain)
                };
                if apps.iter().any(is_taken) {
                    return Err("this address is already taken".into());
                }
                let app = match apps.get_mut(name) {
                    Some(page) if page["kind"] == STATUS_PAGE || page["kind"] == PORTAL => page,
                    _ => reached(apps, name)?,
                };
                if *is_public && app["unrouted"] == true {
                    return Err(
                        "this application has no address: give it a private one first".into(),
                    );
                }
                app["unrouted"] = json!(false);
                app["domain"] = json!(domain);
                app["public"] = json!(is_public);
            }
            Self::Unroute { name, is_unrouted } => {
                let app = reached(apps, name)?;
                if app["kind"] == "site" {
                    return Err("a static site is only its address".into());
                }
                let is_usual = app["domain"].is_null() && app["unrouted"] != true;
                if (app["unrouted"] == true) == *is_unrouted && (*is_unrouted || is_usual) {
                    return Err("this is already so".into());
                }
                app["unrouted"] = json!(is_unrouted);
                if let Some(app) = app.as_object_mut() {
                    app.remove("domain");
                    app.remove("public");
                }
            }
            Self::Redirect {
                name,
                domain,
                is_sent,
            } => {
                let is_taken = |app: &Value| {
                    app["domain"].as_str() == Some(domain)
                        || redirects(app).any(|one| one == domain)
                };
                if *is_sent && apps.values().any(is_taken) {
                    return Err("this address is already taken".into());
                }
                let app = reached(apps, name)?;
                let mut kept: Vec<String> = redirects(app).map(String::from).collect();
                let count = kept.len();
                if *is_sent {
                    if count >= MOST_REDIRECTS {
                        return Err("too many addresses for this application".into());
                    }
                    kept.push(domain.clone());
                } else {
                    kept.retain(|one| one != domain);
                    if kept.len() == count {
                        return Err("this address is not one of this application".into());
                    }
                }
                app["redirects"] = json!(kept);
            }
            Self::Join {
                name,
                is_joined,
                groups,
            } => {
                if *is_joined && !allowed.has_signin {
                    return Err("there is no sign-in on this host".into());
                }
                let app = reached(apps, name)?;
                if (app["signin"] == true) == *is_joined && circles_of(app) == *groups {
                    return Err("this is already so".into());
                }
                app["signin"] = json!(is_joined);
                app["among"] = json!(groups);
            }
            Self::Announce {
                page,
                name,
                is_shown,
            } => {
                let app = match apps.get_mut(name) {
                    Some(app) if app["kind"] == WATCH => app,
                    _ => reached(apps, name)?,
                };
                if *is_shown && !app["sleep"].is_null() {
                    return Err("an application that sleeps is not watched".into());
                }
                let page = apps
                    .get_mut(page)
                    .filter(|page| page["kind"] == STATUS_PAGE)
                    .ok_or("no status page under this name")?;
                let mut shown = page["shown"].as_array().cloned().unwrap_or_default();
                if shown.iter().any(|one| one == name) == *is_shown {
                    return Err("this is already so".into());
                }
                if *is_shown && shown.len() == MOST_SHOWN {
                    return Err("this page shows too many applications".into());
                }
                shown.retain(|one| one != name);
                if *is_shown {
                    shown.push(json!(name));
                }
                page["shown"] = shown.into();
            }
            Self::Share {
                group,
                name,
                is_shared,
            } => {
                if apps.get(group).is_none_or(|app| app["kind"] != GROUP) {
                    return Err("no group of variables under this name".into());
                }
                let app = apps
                    .get_mut(name)
                    .filter(|app| {
                        app["kind"]
                            .as_str()
                            .is_some_and(|kind| CONFIGURED.contains(&kind))
                    })
                    .ok_or("no application under this name takes variables")?;
                let mut groups = groups_of(app);
                if groups.contains(group) == *is_shared {
                    return Err("this is already so".into());
                }
                if *is_shared && groups.len() == MOST_GROUPS {
                    return Err("this application takes too many groups".into());
                }
                groups.retain(|one| one != group);
                if *is_shared {
                    groups.push(group.clone());
                }
                app["groups"] = json!(groups);
            }
            Self::Schedule { name, script, pace } => {
                let app = apps
                    .get_mut(name)
                    .filter(|app| TASKED.iter().any(|kind| app["kind"] == *kind))
                    .ok_or("only a Node application or a Dockerfile has scheduled tasks")?;
                if pace.as_deref() == Some(ALL_THE_TIME) && !app["sleep"].is_null() {
                    return Err(
                        "an application that sleeps has no task running all the time".into(),
                    );
                }
                let mut tasks = app["schedules"].as_object().cloned().unwrap_or_default();
                let was = match pace {
                    Some(pace) => tasks.insert(script.clone(), json!(pace)),
                    None => tasks.remove(script),
                };
                if was.as_ref().and_then(Value::as_str) == pace.as_deref() {
                    return Err("this is already so".into());
                }
                if tasks.len() > MOST_SCHEDULES {
                    return Err("too many tasks are scheduled already".into());
                }
                let is_kept = |one: &Value| {
                    let pace = one.as_str().and_then(|one| tasks.get(one));
                    pace.is_some_and(|pace| pace != ON_DEMAND)
                };
                let suspended = app.get_mut("suspended").and_then(Value::as_array_mut);
                if let Some(suspended) = suspended {
                    suspended.retain(is_kept);
                }
                app["schedules"] = tasks.into();
            }
            Self::Suspend {
                name,
                script,
                is_suspended,
            } => {
                let app = apps.get_mut(name).ok_or("this application is not here")?;
                let pace = app["schedules"][script].as_str();
                if pace.is_none_or(|pace| pace == ON_DEMAND) {
                    return Err("this task has no time to suspend".into());
                }
                let mut suspended = app["suspended"].as_array().cloned().unwrap_or_default();
                if suspended.iter().any(|one| one == script) == *is_suspended {
                    return Err("this is already so".into());
                }
                match is_suspended {
                    true => suspended.push(json!(script)),
                    false => suspended.retain(|one| one != script),
                }
                app["suspended"] = suspended.into();
            }
            Self::Recipe { name, given } => {
                let app = apps
                    .get_mut(name)
                    .filter(|app| app["source"].is_string())
                    .ok_or("only an application built from its code has such settings")?;
                let kind = app["kind"].as_str().unwrap_or_default().to_string();
                let is_known = |setting: &str| match setting {
                    "folder" | "watch" => true,
                    "script" | "node" => ["site", "node"].contains(&kind.as_str()),
                    "result" => kind == "site",
                    _ => kind == "node",
                };
                if let Some((setting, _)) = given.iter().find(|(one, _)| !is_known(one)) {
                    return Err(format!(
                        "{setting} means nothing for this kind of application"
                    ));
                }
                let wanted = match given.is_empty() {
                    true => Value::Null,
                    false => given
                        .iter()
                        .map(|(setting, value)| (setting.clone(), json!(value)))
                        .collect::<Map<_, _>>()
                        .into(),
                };
                if app["recipe"] == wanted {
                    return Err("this is already so".into());
                }
                app["recipe"] = wanted;
            }
            Self::Label { name, labels } => {
                let app = apps
                    .get_mut(name)
                    .filter(|app| PREVIEWED.iter().any(|kind| app["kind"] == *kind))
                    .ok_or("only what is built from a repository is published with others")?;
                if labels_of(app) == *labels {
                    return Err("this is already so".into());
                }
                app["labels"] = json!(labels);
            }
            Self::Hook {
                name,
                label,
                digest,
            } => {
                let app = apps
                    .get_mut(name)
                    .filter(|app| app["source"].is_string())
                    .ok_or("only an application built from its code is published this way")?;
                let mut hooks = app["hooks"].as_object().cloned().unwrap_or_default();
                let was = match digest {
                    Some(digest) => hooks.insert(label.clone(), json!(digest)),
                    None => hooks.remove(label),
                };
                // A name already told to someone is not given to someone else.
                if was.is_some() == digest.is_some() {
                    return Err("this name is taken, or not known".into());
                }
                if hooks.len() > MOST_KEYS {
                    return Err("too many addresses are allowed already".into());
                }
                app["hooks"] = hooks.into();
            }
            Self::Mount {
                name,
                owner,
                folder,
            } => {
                let keeps = |app: &Value| is_boxed(app) && app["data"].is_string();
                if folder.is_some() && !apps.get(owner).is_some_and(keeps) {
                    return Err("no container under this name keeps files".into());
                }
                let app = apps
                    .get_mut(name)
                    .filter(|app| is_boxed(app))
                    .ok_or("only a container reads the files of another one")?;
                let mut mounted = app["mounted"].as_object().cloned().unwrap_or_default();
                let before = mounted.remove(owner);
                if let Some(folder) = folder {
                    let shares = app["shares"].as_object().cloned().unwrap_or_default();
                    let taken = mounted
                        .values()
                        .chain(shares.values())
                        .chain([&app["data"]]);
                    if taken
                        .filter_map(Value::as_str)
                        .any(|one| overlaps(one, folder))
                    {
                        return Err("this folder holds something else in this application".into());
                    }
                    if mounted.len() == MOST_MOUNTED {
                        return Err("this application reads too many others".into());
                    }
                    mounted.insert(owner.clone(), json!(folder));
                }
                if before.as_ref().and_then(Value::as_str) == folder.as_deref() {
                    return Err("this is already so".into());
                }
                app["mounted"] = json!(mounted);
            }
            Self::Attach { name, database } => {
                let is_database =
                    |name: &String| apps.get(name).is_some_and(|app| app["kind"] == "database");
                if !database.as_ref().is_none_or(is_database) {
                    return Err("no database was created under this name".into());
                }
                let app = apps
                    .get_mut(name)
                    .filter(|app| app["kind"] == "node")
                    .ok_or("only a Node application is given a database")?;
                if app["database"] == true {
                    return Err("this application has its own database".into());
                }
                let wanted = json!(database);
                if app["attached"] == wanted {
                    return Err("this is already so".into());
                }
                app["attached"] = wanted;
            }
            Self::Sleep { name, minutes } => {
                let port = free_port(apps);
                let is_shown = |page: &Value| {
                    let shown = page["shown"].as_array();
                    shown.is_some_and(|shown| shown.iter().any(|one| one == name))
                };
                if minutes.is_some() && apps.values().any(is_shown) {
                    return Err(
                        "a status page shows this application, which has to be watched".into(),
                    );
                }
                let app = apps
                    .get_mut(name)
                    .filter(|app| app["kind"] == "node")
                    .ok_or("only a Node application sleeps without visitors")?;
                let paces = app["schedules"].as_object();
                let is_worked =
                    paces.is_some_and(|paces| paces.values().any(|pace| pace == ALL_THE_TIME));
                if minutes.is_some() && is_worked {
                    return Err("one of its tasks runs all the time".into());
                }
                let is_asked = app["indicators"].as_object().is_some_and(|i| !i.is_empty());
                if minutes.is_some() && is_asked {
                    return Err("its tile shows figures, which would wake it each time".into());
                }
                if minutes.is_some() && app["scraped"].is_string() {
                    return Err("its measures are collected, which would wake it each time".into());
                }
                let port = app["sleep"]["port"].as_u64().unwrap_or(port);
                let wanted = minutes.map(|minutes| json!({ "port": port, "minutes": minutes }));
                let wanted = wanted.unwrap_or_default();
                if app["sleep"] == wanted {
                    return Err("this is already so".into());
                }
                app["sleep"] = wanted;
            }
            Self::Key { name, label, key } => {
                let app = apps
                    .get_mut(name)
                    .filter(|app| app["source"] == PUSHED)
                    .ok_or("only an application created to be pushed to has keys")?;
                let mut keys = app["keys"].as_object().cloned().unwrap_or_default();
                let was = match key {
                    Some(key) => keys.insert(label.clone(), json!(key)),
                    None => keys.remove(label),
                };
                if was.as_ref().and_then(Value::as_str) == key.as_deref() {
                    return Err("this is already so".into());
                }
                if keys.len() > MOST_KEYS {
                    return Err("too many keys are allowed already".into());
                }
                app["keys"] = keys.into();
            }
            Self::Proxy { name, bounds } => {
                let app = reached(apps, name)?;
                let wanted =
                    bounds.map(|(body, seconds)| json!({"body": body, "seconds": seconds}));
                if app["proxy"] == json!(wanted) {
                    return Err("this is already so".into());
                }
                app["proxy"] = json!(wanted);
            }
            Self::Header {
                name,
                header,
                value,
            } => {
                let app = reached(apps, name)?;
                let mut headers = app["headers"].as_object().cloned().unwrap_or_default();
                let before = headers.clone();
                headers.retain(|one, _| !one.eq_ignore_ascii_case(header));
                if let Some(value) = value {
                    headers.insert(header.clone(), json!(value));
                }
                if headers == before {
                    return Err("this is already so".into());
                }
                if headers.len() > MOST_HEADERS {
                    return Err("too many headers are added already".into());
                }
                app["headers"] = headers.into();
            }
            Self::Before { name, script } => {
                let app = apps
                    .get_mut(name)
                    .filter(|app| TASKED.iter().any(|kind| app["kind"] == *kind))
                    .ok_or(
                        "only a Node application or a Dockerfile has a task before its releases",
                    )?;
                if app["before"].as_str() == script.as_deref() {
                    return Err("this is already so".into());
                }
                app["before"] = json!(script);
            }
            Self::After { name, script } => {
                let app = apps
                    .get_mut(name)
                    .filter(|app| TASKED.iter().any(|kind| app["kind"] == *kind))
                    .ok_or(
                        "only a Node application or a Dockerfile has a task after its releases",
                    )?;
                if app["after"].as_str() == script.as_deref() {
                    return Err("this is already so".into());
                }
                app["after"] = json!(script);
            }
            Self::Previews { name, is_on } => {
                let port = free_port(apps);
                let app = apps
                    .get_mut(name)
                    .filter(|app| PREVIEWED.iter().any(|kind| app["kind"] == *kind))
                    .ok_or("only what is built from a repository has previews")?;
                if app["previews"].is_u64() == *is_on {
                    return Err("this is already so".into());
                }
                // An address is read from its end: this name would be read two ways.
                if *is_on && name.contains("--") {
                    return Err("a name with \"--\" has no previews".into());
                }
                app["previews"] = is_on.then_some(port).into();
            }
            Self::Stages { name, plan } => {
                let port = free_port(apps);
                let app = apps
                    .get_mut(name)
                    .filter(|app| app["kind"] == "node")
                    .ok_or("only a Node application shows its releases by steps")?;
                let port = app["stages"]["port"].as_u64().unwrap_or(port);
                let wanted = plan.as_ref().map(
                    |plan| json!({ "port": port, "steps": plan.steps, "minutes": plan.minutes }),
                );
                let wanted = wanted.unwrap_or_default();
                if app["stages"] == wanted {
                    return Err("this is already so".into());
                }
                app["stages"] = wanted;
            }
            Self::Pages { name, minutes } => {
                let port = free_port(apps);
                let app = apps
                    .get_mut(name)
                    .filter(|app| app["kind"] == "node")
                    .ok_or("only a Node application keeps its open pages on their release")?;
                let port = app["pages"]["port"].as_u64().unwrap_or(port);
                let wanted = minutes.map(|minutes| json!({ "port": port, "minutes": minutes }));
                let wanted = wanted.unwrap_or_default();
                if app["pages"] == wanted {
                    return Err("this is already so".into());
                }
                app["pages"] = wanted;
            }
            Self::Copies { name, kept } => {
                const KINDS: [&str; 3] = ["node", "dockerfile", "compose"];
                let port = free_port(apps);
                let app = apps
                    .get_mut(name)
                    .filter(|app| {
                        app["kind"]
                            .as_str()
                            .is_some_and(|kind| KINDS.contains(&kind))
                    })
                    .ok_or("only an application built from a repository has copies of its pages")?;
                let port = app["copies"]["port"].as_u64().unwrap_or(port);
                let wanted = kept.as_ref().map(
                    |kept| json!({ "port": port, "seconds": kept.seconds, "paths": kept.paths }),
                );
                let wanted = wanted.unwrap_or_default();
                if app["copies"] == wanted {
                    return Err("this is already so".into());
                }
                app["copies"] = wanted;
            }
            Self::Images { name, sizes } => {
                const KINDS: [&str; 4] = ["site", "node", "dockerfile", "compose"];
                let port = free_port(apps);
                let app = apps
                    .get_mut(name)
                    .filter(|app| {
                        app["kind"]
                            .as_str()
                            .is_some_and(|kind| KINDS.contains(&kind))
                    })
                    .ok_or("only what is built from a repository has its images resized")?;
                let port = app["images"]["port"].as_u64().unwrap_or(port);
                let wanted = sizes.as_ref().map(|sizes| {
                    json!({
                        "port": port,
                        "widths": sizes.widths,
                        "qualities": sizes.qualities,
                        "origins": sizes.origins,
                    })
                });
                let wanted = wanted.unwrap_or_default();
                if app["images"] == wanted {
                    return Err("this is already so".into());
                }
                app["images"] = wanted;
            }
            Self::Follow { name, is_followed } => {
                if *is_followed && !allowed.has_backup {
                    return Err("this host makes no backup to go back to".into());
                }
                let app = apps
                    .get_mut(name)
                    .filter(|app| app["kind"] == "image")
                    .ok_or("no image declared under this name")?;
                if (app["follow"] == true) == *is_followed {
                    return Err("this is already so".into());
                }
                app["follow"] = json!(is_followed);
            }
            Self::Limit { name, rate } => {
                let app = reached(apps, name)?;
                if app["limit"].as_u64() == rate.map(u64::from) {
                    return Err("this is already so".into());
                }
                app["limit"] = json!(rate);
            }
            Self::Maintain { name, notice } => {
                let app = reached(apps, name)?;
                if app["maintenance"].as_str() == notice.as_deref() {
                    return Err("this is already so".into());
                }
                app["maintenance"] = json!(notice);
            }
            Self::Forward { name, from, to } => {
                let app = reached(apps, name)?;
                let mut moved = app["moved"].as_object().cloned().unwrap_or_default();
                let wanted = to
                    .as_ref()
                    .map(|(to, is_kept)| json!({ "to": to, "permanent": is_kept }));
                if moved.get(from) == wanted.as_ref() {
                    return Err("this is already so".into());
                }
                match wanted {
                    Some(wanted) => moved.insert(from.clone(), wanted),
                    None => moved.remove(from),
                };
                if moved.len() > MOST_MOVED {
                    return Err("too many paths are sent elsewhere already".into());
                }
                // Each is sent once: no chain, and so no circle.
                let arrivals = moved.values().filter_map(|one| one["to"].as_str());
                let mut local = arrivals.filter(|to| to.starts_with('/'));
                if local.any(|to| moved.keys().any(|rule| is_covered(to, rule))) {
                    return Err("this would be sent elsewhere again".into());
                }
                app["moved"] = moved.into();
            }
            Self::Audience { name, is_followed } => {
                let app = reached(apps, name)?;
                if (app["audience"] == true) == *is_followed {
                    return Err("this is already so".into());
                }
                app["audience"] = json!(is_followed);
            }
            Self::Indicate {
                name,
                label,
                figure,
            } => {
                let app = reached(apps, name)?;
                if figure.is_some() && app["kind"] == "site" {
                    return Err("a static site tells nothing of itself".into());
                }
                if figure.is_some() && app["sleep"].is_object() {
                    return Err("this application sleeps, and would be woken each time".into());
                }
                if figure.is_some() && app["signin"] != true {
                    return Err("without the sign-in, this application has no tile".into());
                }
                let mut held = app["indicators"].as_object().cloned().unwrap_or_default();
                let wanted = figure.as_ref().map(Figure::kept);
                if held.get(label) == wanted.as_ref() {
                    return Err("this is already so".into());
                }
                match wanted {
                    Some(wanted) => held.insert(label.clone(), wanted),
                    None => held.remove(label),
                };
                if held.len() > MOST_INDICATORS {
                    return Err("a tile shows four figures at most".into());
                }
                app["indicators"] = Value::Object(held);
            }
            Self::Rule { name, label, rule } => {
                let app = reached(apps, name)?;
                if rule.is_some() && !app["scraped"].is_string() {
                    return Err("its measures are not read yet".into());
                }
                let mut held = app["rules"].as_object().cloned().unwrap_or_default();
                if held.get(label).and_then(Value::as_str) == rule.as_deref() {
                    return Err("this is already so".into());
                }
                match rule {
                    Some(rule) => held.insert(label.clone(), json!(rule)),
                    None => held.remove(label),
                };
                if held.len() > MOST_RULES {
                    return Err("an application has ten alerts on its measures at most".into());
                }
                app["rules"] = Value::Object(held);
            }
            Self::Admit { name, path } => {
                if path.is_some() && !allowed.has_terms {
                    return Err("this host asks certificates to no authority".into());
                }
                let app = reached(apps, name)?;
                if app["admitted"].as_str() == path.as_deref() {
                    return Err("this is already so".into());
                }
                app["admitted"] = json!(path);
            }
            Self::Scrape { name, path } => {
                let app = reached(apps, name)?;
                if path.is_some() && app["kind"] == "site" {
                    return Err("a static site measures nothing of itself".into());
                }
                if path.is_some() && app["sleep"].is_object() {
                    return Err("this application sleeps, and would be woken each time".into());
                }
                let ruled = app["rules"].as_object().is_some_and(|r| !r.is_empty());
                if path.is_none() && ruled {
                    return Err("alerts look at these measures: remove them first".into());
                }
                if app["scraped"].as_str() == path.as_deref() {
                    return Err("this is already so".into());
                }
                app["scraped"] = json!(path);
            }
            Self::Connect {
                name,
                share,
                folder,
            } => {
                if folder.is_some() && !allowed.shares.contains(share) {
                    return Err("this host has no share under this name".into());
                }
                let app = apps
                    .get_mut(name)
                    .filter(|app| is_boxed(app))
                    .ok_or("only a container is given a share")?;
                let mut shares = app["shares"].as_object().cloned().unwrap_or_default();
                let before = shares.remove(share);
                if let Some(folder) = folder {
                    let read = app["mounted"].as_object().cloned().unwrap_or_default();
                    let taken = shares.values().chain(read.values()).chain([&app["data"]]);
                    if taken
                        .filter_map(Value::as_str)
                        .any(|one| overlaps(one, folder))
                    {
                        return Err("this folder holds something else in this application".into());
                    }
                    shares.insert(share.clone(), json!(folder));
                }
                if before.as_ref().and_then(Value::as_str) == folder.as_deref() {
                    return Err("this is already so".into());
                }
                app["shares"] = json!(shares);
            }
            Self::Cache {
                name,
                path,
                seconds,
            } => {
                let app = reached(apps, name)?;
                if app["kind"] == "site" {
                    return Err("a static site is already served from its files".into());
                }
                let mut kept = app["cached"].as_object().cloned().unwrap_or_default();
                let wanted = seconds.map(Value::from);
                if kept.get(path) == wanted.as_ref() {
                    return Err("this is already so".into());
                }
                match wanted {
                    Some(_) if !kept.contains_key(path) && kept.len() >= MOST_CACHED => {
                        return Err("too many paths kept for this application".into());
                    }
                    Some(delay) => kept.insert(path.clone(), delay),
                    None => kept.remove(path),
                };
                app["cached"] = json!(kept);
            }
            Self::Path { name, path, answer } => {
                if let Some(answer) = answer {
                    let target = reached(apps, &answer.target)?;
                    if target["kind"] == "site" {
                        return Err("a static site has no service to answer a path".into());
                    }
                }
                let app = reached(apps, name)?;
                let mut paths = app["paths"].as_object().cloned().unwrap_or_default();
                let wanted = answer.as_ref().map(|one| {
                    json!({ "to": one.target, "strip": one.is_stripped, "open": one.is_opened })
                });
                if paths.get(path) == wanted.as_ref() {
                    return Err("this is already so".into());
                }
                match wanted {
                    Some(_) if !paths.contains_key(path) && paths.len() >= MOST_PATHS => {
                        return Err("too many paths of this address are answered by others".into());
                    }
                    Some(one) => paths.insert(path.clone(), one),
                    None => paths.remove(path),
                };
                app["paths"] = json!(paths);
            }
            Self::Purge(name) => {
                let app = reached(apps, name)?;
                if app["cached"].as_object().is_none_or(Map::is_empty) {
                    return Err("no path of this application is kept".into());
                }
                app["purged"] = json!(app["purged"].as_u64().unwrap_or(0) + 1);
            }
            Self::Reader { name, is_made } => {
                let (app, _) = keyed(apps, name)?;
                if !is_made && app["unread"] == true {
                    return Err("this is already so".into());
                }
                if *is_made {
                    app["reader"] = json!(app["reader"].as_u64().unwrap_or(1) + 1);
                }
                app["unread"] = json!(!is_made);
            }
            Self::Trust { name, key } => {
                let (app, forge) = keyed(apps, name)?;
                if KNOWN_FORGES.contains(&forge.as_str()) {
                    return Err("the key of this forge comes with Nidril".into());
                }
                if app["trusted"] == json!(key) {
                    return Err("this is already so".into());
                }
                app["trusted"] = json!(key);
            }
            Self::Vouch { name, is_asked } => {
                if *is_asked && !allowed.has_authority {
                    return Err("this host has no authority to ask certificates of".into());
                }
                let app = reached(apps, name)?;
                if (app["vouched"] == true) == *is_asked {
                    return Err("this is already so".into());
                }
                app["vouched"] = json!(is_asked);
            }
            Self::Measure { name, is_measured } => {
                let app = reached(apps, name)?;
                if (app["measured"] == true) == *is_measured {
                    return Err("this is already so".into());
                }
                app["measured"] = json!(is_measured);
            }
            Self::Visitor {
                name,
                address,
                is_refused,
            } => {
                let app = reached(apps, name)?;
                let mut refused: Vec<Value> =
                    app["refused"].as_array().cloned().unwrap_or_default();
                let known = refused.iter().position(|one| one == address);
                match (known, is_refused) {
                    (None, true) if refused.len() >= MOST_REFUSED => {
                        return Err("too many addresses are refused already".into())
                    }
                    (None, true) => refused.push(json!(address)),
                    (Some(at), false) => drop(refused.remove(at)),
                    _ => return Err("this is already so".into()),
                }
                app["refused"] = json!(refused);
            }
            Self::Port { number, is_open } => {
                if apps
                    .get(FIREWALL)
                    .is_some_and(|app| app["kind"] != FIREWALL)
                {
                    return Err("this name is already taken".into());
                }
                let mut ports: Vec<u64> = apps
                    .get(FIREWALL)
                    .and_then(|app| app["ports"].as_array())
                    .map(|ports| ports.iter().filter_map(Value::as_u64).collect())
                    .unwrap_or_default();
                let was_open = ports.contains(&u64::from(*number));
                if *is_open && !allowed.ports.contains(number) {
                    return Err("this host does not let this port be opened from here".into());
                }
                if *is_open && was_open {
                    return Err("this port is already open".into());
                }
                if !is_open && !was_open {
                    return Err("this port was not opened from here".into());
                }
                ports.retain(|port| *port != u64::from(*number));
                if *is_open {
                    ports.push(u64::from(*number));
                }
                ports.sort_unstable();
                if ports.is_empty() {
                    apps.remove(FIREWALL);
                } else {
                    apps.insert(FIREWALL.into(), json!({ "kind": FIREWALL, "ports": ports }));
                }
            }
            Self::Warn { rule, is_on } => {
                if apps.get(ALERTS).is_some_and(|app| app["kind"] != ALERTS) {
                    return Err("this name is already taken".into());
                }
                let mut off = quiet(apps);
                if off.contains(rule) != *is_on {
                    return Err("this is already so".into());
                }
                off.retain(|one| one != rule);
                if !is_on {
                    off.push(rule.clone());
                }
                off.sort_unstable();
                if off.is_empty() {
                    apps.remove(ALERTS);
                } else {
                    apps.insert(ALERTS.into(), json!({ "kind": ALERTS, "off": off }));
                }
            }
            Self::Use { role, tool } => {
                if apps.get(role).is_some_and(|app| app["kind"] != "brick") {
                    return Err("this name is already taken".into());
                }
                apps.insert(role.clone(), json!({ "kind": "brick", "tool": tool }));
            }
            _ if apps.contains_key(self.name()) => return Err("this name is already taken".into()),
            Self::Database(name) => {
                apps.insert(name.clone(), json!({ "kind": "database" }));
            }
            Self::MariaDb(name) => {
                apps.insert(name.clone(), json!({ "kind": "database", "tool": MARIADB }));
            }
            Self::Group(name) => {
                apps.insert(name.clone(), json!({ "kind": GROUP }));
            }
            Self::StatusPage(name) => {
                apps.insert(name.clone(), json!({ "kind": STATUS_PAGE }));
            }
            Self::Portal(name) => {
                if !allowed.has_signin {
                    return Err("there is no sign-in on this host".into());
                }
                apps.insert(name.clone(), json!({ "kind": PORTAL, "signin": true }));
            }
            Self::Link {
                name,
                address,
                groups,
            } => {
                apps.insert(
                    name.clone(),
                    json!({ "kind": LINK, "address": address, "among": groups }),
                );
            }
            Self::Signal {
                name,
                every,
                digest,
            } => {
                let signal = json!({ "kind": SIGNAL, "every": every, "digest": digest });
                apps.insert(name.clone(), signal);
            }
            Self::Relay {
                name,
                domain,
                device,
                is_secure,
            } => {
                if !allowed.is_public {
                    return Err("this host lets nothing be made public from here".into());
                }
                if apps.get(device).is_none_or(|app| app["kind"] != DEVICE) {
                    return Err("no device of the private network has this name".into());
                }
                if apps.values().any(|app| {
                    app["domain"].as_str() == Some(domain)
                        || redirects(app).any(|one| one == domain)
                }) {
                    return Err("this address is already taken".into());
                }
                let relay = json!({ "kind": RELAY, "domain": domain, "public": true, "device": device, "secure": is_secure });
                apps.insert(name.clone(), relay);
            }
            Self::Uplink {
                name,
                endpoint,
                key,
                address,
            } => {
                if apps.values().any(|app| app["kind"] == UPLINK) {
                    return Err("this host already calls a gateway: remove it first".into());
                }
                let uplink = json!({ "kind": UPLINK, "endpoint": endpoint, "key": key, "address": address.to_string() });
                apps.insert(name.clone(), uplink);
            }
            Self::Mesh(address) => {
                let mesh = json!({ "kind": MESH, "address": address.to_string() });
                apps.insert(MESH.into(), mesh);
            }
            Self::Device { name, key } => {
                if !allowed.has_network {
                    return Err("there is no private network on this host".into());
                }
                let devices = || apps.values().filter(|app| app["kind"] == DEVICE);
                if devices().any(|app| app["key"] == key.as_str()) {
                    return Err("another device has this key".into());
                }
                let number = DEVICES
                    .into_iter()
                    .find(|number| devices().all(|app| app["number"] != *number))
                    .ok_or("the private network is full")?;
                let device = json!({ "kind": DEVICE, "key": key, "number": number });
                apps.insert(name.clone(), device);
            }
            Self::Unit { name, unit } => {
                apps.insert(name.clone(), json!({ "kind": UNIT, "unit": unit }));
            }
            Self::Watch { name, address } => {
                apps.insert(name.clone(), json!({ "kind": WATCH, "address": address }));
            }
            Self::Compose {
                name,
                source,
                branch,
                entry,
                port,
            } => {
                let app = json!({
                    "kind": "compose",
                    "source": source,
                    "repository": named(source, name),
                    "branch": branch,
                    "port": free_port(apps),
                    "entry": entry,
                    "inner": port,
                });
                apps.insert(name.clone(), app);
            }
            Self::Dockerfile {
                name,
                source,
                branch,
                port,
                data,
            } => {
                let app = json!({
                    "kind": "dockerfile",
                    "source": source,
                    "repository": named(source, name),
                    "branch": branch,
                    "port": free_port(apps),
                    "inner": port,
                    "data": data,
                });
                apps.insert(name.clone(), app);
            }
            Self::Image {
                name,
                image,
                port,
                data,
                memory,
            } => {
                let app = json!({
                    "kind": "image",
                    "image": image,
                    "port": free_port(apps),
                    "inner": port,
                    "data": data,
                    "memory": memory,
                    "asked": 1,
                });
                apps.insert(name.clone(), app);
            }
            Self::Application {
                kind,
                name,
                source,
                branch,
                database,
                cache,
            } => {
                let app = json!({
                    "kind": kind.word(),
                    "source": source,
                    "repository": named(source, name),
                    "branch": branch,
                    "port": free_port(apps),
                    "database": database,
                    "cache": cache,
                });
                apps.insert(name.clone(), app);
            }
        }
        Ok(())
    }
}

fn free_port(apps: &Map<String, Value>) -> u64 {
    apps.values()
        .flat_map(|app| {
            [
                &app["port"],
                &app["previews"],
                &app["stages"]["port"],
                &app["pages"]["port"],
                &app["images"]["port"],
                &app["copies"]["port"],
                &app["sleep"]["port"],
            ]
            .map(Value::as_u64)
        })
        .flatten()
        .max()
        .map_or(FIRST_PORT, |port| port + 2)
}

/// `ANON_KEY=VITE_KEY,address=VITE_URL`. What says it is secret never goes under
/// a name for everyone.
fn borrowed(text: &str) -> Option<Vec<(String, String)>> {
    let names: Option<Vec<(String, String)>> = text
        .split(',')
        .map(|one| {
            let (from, to) = one.split_once('=')?;
            let is_known = from == ADDRESS || is_variable(from);
            let is_safe = !(is_public(to) && says_secret(from));
            (is_known && is_variable(to) && is_safe).then(|| (from.into(), to.into()))
        })
        .collect();
    let names = names.filter(|names| names.len() <= MOST_BORROWED)?;
    let once: BTreeSet<&String> = names.iter().map(|(_, to)| to).collect();
    (once.len() == names.len()).then_some(names)
}

/// Refused when nothing may overwrite what this application keeps.
pub(crate) fn overwritable(file: &Path, name: &str) -> Result<(), String> {
    let apps = read(file)?;
    match apps.get(name).is_some_and(|app| app["protected"] == true) {
        true => Err(PROTECTED.into()),
        false => Ok(()),
    }
}

pub(crate) fn read(file: &Path) -> Result<Map<String, Value>, String> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("declarations unreadable: {e}")),
    };
    let value: Value =
        serde_json::from_str(&text).map_err(|e| format!("declarations unreadable: {e}"))?;
    Ok(value["apps"].as_object().cloned().unwrap_or_default())
}

/// In the order they were given: for a same name, the last one prevails.
fn groups_of(app: &Value) -> Vec<String> {
    app["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|group| group.as_str().map(String::from))
        .collect()
}

/// An application that has an address.
fn redirects(app: &Value) -> impl Iterator<Item = &str> {
    let sent = app["redirects"].as_array().map_or(&[][..], Vec::as_slice);
    sent.iter().filter_map(Value::as_str)
}

fn reached<'a>(apps: &'a mut Map<String, Value>, name: &str) -> Result<&'a mut Value, String> {
    apps.get_mut(name)
        .filter(|app| app["port"].is_u64())
        .ok_or_else(|| "no application declared under this name".into())
}

/// Why the domains of customers could not be answered any more. One application has
/// them, and whoever comes by them is not asked who they are.
fn unfit(apps: &Map<String, Value>) -> Option<&'static str> {
    let mut admitting = apps.values().filter(|app| app["admitted"].is_string());
    let app = admitting.next()?;
    if admitting.next().is_some() {
        return Some("another application already answers the domains of its customers");
    }
    if app["kind"] == "site" {
        return Some("a static site cannot say which domains it knows");
    }
    if app["public"] != true {
        return Some("only a public application answers the domains of its customers");
    }
    if app["signin"] == true || app["vouched"] == true {
        return Some("the domains of its customers do not go with a sign-in or a certificate");
    }
    app["sleep"]
        .is_object()
        .then_some("an application that sleeps cannot say which domains it knows")
}

/// Why something would be asked of an address that an application does not have. What
/// is said of the visitors of an application goes before its address does.
fn out_of_sight(apps: &Map<String, Value>) -> Option<String> {
    let is_hidden = |app: &Value| app["unrouted"] == true;
    let wanted = apps.values().filter(|app| is_hidden(app)).find_map(|app| {
        let held = ADDRESSED.iter().find(|(key, _)| is_held(&app[*key]));
        held.map(|(_, what)| format!("this goes only with an address: {what}"))
    });
    wanted.or_else(|| {
        // A browser and a container have a loopback of their own.
        let is_lost = |app: &Value| {
            let lent = app["borrowed"].as_object().into_iter().flatten();
            let hidden = lent.filter(|(owner, _)| apps.get(*owner).is_some_and(is_hidden));
            let mut given = hidden.filter_map(|(_, names)| names.as_object()).flatten();
            given.any(|(to, from)| from == ADDRESS && (app["kind"] != "node" || is_public(to)))
        };
        apps.values().any(is_lost).then(|| {
            "without an address, an application is only seen by the Node applications of the host"
                .into()
        })
    })
}

pub(crate) fn is_held(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::Array(list) => !list.is_empty(),
        Value::Object(all) => !all.is_empty(),
        _ => true,
    }
}

/// The paths of an address that others answer, each with who does.
fn answers(app: &Value) -> impl Iterator<Item = (&String, &Value)> {
    app["paths"].as_object().into_iter().flatten()
}

fn leads_to(app: &Value, name: &str) -> bool {
    answers(app).any(|(_, one)| one["to"] == name)
}

/// Why a path could not be answered by another application any more. The rules of the
/// address are the ones that hold there: whoever asks more by its own is not reached.
fn astray(apps: &Map<String, Value>) -> Option<&'static str> {
    apps.values().find_map(|app| {
        answers(app).find_map(|(path, one)| {
            let target = one["to"].as_str().and_then(|to| apps.get(to))?;
            less_guarded(app, target, one["open"] == true).or_else(|| claimed(app, path))
        })
    })
}

fn less_guarded(app: &Value, target: &Value, is_opened: bool) -> Option<&'static str> {
    if answers(target).next().is_some() {
        return Some("an application that answers a path of another has no such path itself");
    }
    if app["public"] == true && target["public"] != true && !is_opened {
        return Some("a private application would answer a path of a public address: say public at the end of this path, or remove it");
    }
    if target["signin"] == true && app["signin"] != true {
        return Some("an application that asks for the sign-in answers only the paths of one that asks for it too");
    }
    let (asked, admitted) = (circles_of(target), circles_of(app));
    if !asked.is_empty()
        && (admitted.is_empty() || admitted.iter().any(|group| !asked.contains(group)))
    {
        return Some("this path would let in groups that the application behind it does not");
    }
    (target["vouched"] == true && app["vouched"] != true).then_some(
        "an application that asks for a certificate answers only the paths of one that asks for it too",
    )
}

/// Kept or copied by the host, this path would not reach the one that answers it.
fn claimed(app: &Value, path: &str) -> Option<&'static str> {
    let below = format!("{path}{BELOW}");
    let copied = app["copies"]["paths"].as_array().into_iter().flatten();
    app["cached"]
        .as_object()
        .into_iter()
        .flat_map(Map::keys)
        .map(String::as_str)
        .chain(copied.filter_map(Value::as_str))
        .any(|one| is_covered(one, &below))
        .then_some("the answers of this path are already kept for the application itself")
}

/// The services of the host that are only looked at, by the name they were given.
pub(crate) fn units(file: &Path) -> Result<Vec<(String, String)>, String> {
    Ok(read(file)?
        .iter()
        .filter(|(_, app)| app["kind"] == UNIT)
        .filter_map(|(name, app)| Some((name.clone(), app["unit"].as_str()?.to_string())))
        .collect())
}

/// The usual alerts that are off.
fn quiet(apps: &Map<String, Value>) -> Vec<String> {
    apps.get(ALERTS)
        .filter(|app| app["kind"] == ALERTS)
        .and_then(|app| app["off"].as_array())
        .map(|off| {
            off.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// What is declared, and how the last application of it ended.
pub(crate) fn list(file: &Path, readers: Option<&Path>) -> Result<String, String> {
    let apps = read(file)?;
    let mut lines: Vec<String> = apps
        .iter()
        .filter(|(_, app)| app["kind"] != FIREWALL && app["kind"] != ALERTS)
        .map(|(name, app)| {
            let kind = app["kind"].as_str().unwrap_or("unknown");
            match app["tool"].as_str() {
                Some(tool) => format!("{name} {kind} {tool}"),
                None => format!("{name} {kind}"),
            }
        })
        .collect();
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let domain = app["domain"].as_str()?;
        let reach = if app["public"] == true {
            "public"
        } else {
            "private"
        };
        Some(format!("route={name} {domain} {reach}"))
    }));
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["unrouted"] == true)
            .map(|(name, _)| format!("unrouted={name}")),
    );
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["kind"] == WATCH || app["kind"] == LINK)
            .filter_map(|(name, app)| {
                let kind = app["kind"].as_str()?;
                Some(format!("{kind}={name} {}", app["address"].as_str()?))
            }),
    );
    if let Some(mesh) = apps.get(MESH).filter(|app| app["kind"] == MESH) {
        lines.extend(mesh["address"].as_str().map(|one| format!("meshed={one}")));
        let peers = mesh["peers"].as_object().into_iter().flatten();
        lines.extend(
            peers.filter_map(|(host, one)| {
                Some(format!("peer={host} {}", one["address"].as_str()?))
            }),
        );
    }
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let hosts = app["serves"].as_array().filter(|hosts| !hosts.is_empty())?;
        let hosts: Vec<&str> = hosts.iter().filter_map(Value::as_str).collect();
        let port = app["port"].as_u64()? + SERVED_ABOVE;
        Some(format!("served={name} {port} {}", hosts.join(",")))
    }));
    lines.extend(
        apps.iter()
            .filter_map(|(name, app)| Some((name, app["reaches"].as_object()?)))
            .flat_map(|(name, places)| places.iter().map(move |one| (name, one)))
            .filter_map(|(name, (variable, one))| {
                let (service, host) = (one["service"].as_str()?, one["host"].as_str()?);
                let port = one["port"].as_u64()?;
                Some(format!("reached={name} {variable} {service} {host} {port}"))
            }),
    );
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["kind"] == DEVICE)
            .filter_map(|(name, app)| Some(format!("numbered={name} {}", app["number"].as_u64()?))),
    );
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["kind"] == SIGNAL)
            .filter_map(|(name, app)| Some(format!("signal={name} {}", app["every"].as_str()?))),
    );
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["vouched"] == true)
            .map(|(name, _)| format!("vouched={name}")),
    );
    lines
        .extend(apps.iter().filter_map(|(name, app)| {
            Some(format!("scraped={name} {}", app["scraped"].as_str()?))
        }));
    lines.extend(apps.iter().flat_map(|(name, app)| {
        let shown = app["indicators"].as_object().cloned().unwrap_or_default();
        let told = move |(label, one): (String, Value)| {
            Some(format!("indicator={name} {label} {}", Figure::read(&one)?))
        };
        shown.into_iter().filter_map(told).collect::<Vec<_>>()
    }));
    lines.extend(apps.iter().flat_map(|(name, app)| {
        let rules = app["rules"].as_object().cloned().unwrap_or_default();
        let told = move |(label, rule): (String, Value)| {
            Some(format!("rule={name} {label} {}", rule.as_str()?))
        };
        rules.into_iter().filter_map(told).collect::<Vec<_>>()
    }));
    lines.extend(apps.iter().flat_map(|(name, app)| {
        let shares = app["shares"].as_object().cloned().unwrap_or_default();
        shares.into_iter().filter_map(move |(share, folder)| {
            Some(format!("connected={name} {share} {}", folder.as_str()?))
        })
    }));
    lines.extend(apps.iter().flat_map(|(name, app)| {
        let kept = app["cached"].as_object().cloned().unwrap_or_default();
        kept.into_iter()
            .map(move |(path, delay)| format!("cached={name} {path} {delay}"))
    }));
    lines.extend(apps.iter().flat_map(|(name, app)| {
        answers(app).filter_map(move |(path, one)| {
            let strip = if one["strip"] == true { " strip" } else { "" };
            let open = if one["open"] == true { " public" } else { "" };
            Some(format!(
                "path={name} {path} {}{strip}{open}",
                one["to"].as_str()?
            ))
        })
    }));
    lines.extend(
        apps.iter().filter_map(|(name, app)| {
            Some(format!("admitted={name} {}", app["admitted"].as_str()?))
        }),
    );
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["kind"] == RELAY)
            .filter_map(|(name, app)| {
                let how = if app["secure"] == true {
                    "https"
                } else {
                    "http"
                };
                let (domain, device) = (app["domain"].as_str()?, app["device"].as_str()?);
                Some(format!("relayed={name} {domain} {device} {how}"))
            }),
    );
    let off = quiet(&apps);
    lines.extend((!off.is_empty()).then(|| format!("quiet={}", off.join(","))));
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["signin"] == true)
            .map(|(name, _)| format!("join={name}")),
    );
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let groups = circles_of(app);
        (!groups.is_empty()).then(|| format!("among={name} {}", groups.join(",")))
    }));
    lines.extend(apps.iter().flat_map(|(name, app)| {
        groups_of(app)
            .into_iter()
            .map(move |group| format!("share={name} {group}"))
    }));
    lines.extend(
        apps.iter()
            .filter_map(|(name, app)| Some((name, app["schedules"].as_object()?)))
            .flat_map(|(name, tasks)| tasks.iter().map(move |task| (name, task)))
            .filter_map(|(name, (script, pace))| {
                Some(format!("schedule={name} {script} {}", pace.as_str()?))
            }),
    );
    lines.extend(apps.iter().flat_map(|(name, app)| {
        let suspended = app["suspended"].as_array().cloned().unwrap_or_default();
        suspended
            .into_iter()
            .filter_map(move |script| Some(format!("suspended={name} {}", script.as_str()?)))
    }));
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["previews"].is_u64())
            .map(|(name, _)| format!("previews={name}")),
    );
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let steps = app["stages"]["steps"].as_array()?;
        let steps: Vec<String> = steps.iter().map(Value::to_string).collect();
        let pace = app["stages"]["minutes"].as_u64();
        let pace = pace.map_or(BY_HAND.into(), |minutes| minutes.to_string());
        Some(format!("stages={name} {} {pace}", steps.join(",")))
    }));
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let minutes = app["pages"]["minutes"].as_u64()?;
        Some(format!("pages={name} {minutes}"))
    }));
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let paths: Vec<&str> = app["copies"]["paths"]
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let seconds = app["copies"]["seconds"].as_u64()?;
        Some(format!("copies={name} {seconds} {}", paths.join(" ")))
    }));
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let listed = |key: &str, between: &str| {
            let all = app["images"][key].as_array()?;
            let words: Vec<String> = all
                .iter()
                .map(|one| one.as_str().map_or(one.to_string(), str::to_string))
                .collect();
            Some(words.join(between))
        };
        let (widths, qualities) = (listed("widths", ",")?, listed("qualities", ",")?);
        let line = format!(
            "images={name} {widths} {qualities} {}",
            listed("origins", " ")?
        );
        Some(line.trim_end().to_string())
    }));
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["follow"] == true)
            .map(|(name, _)| format!("follow={name}")),
    );
    lines.extend(apps.iter().flat_map(|(name, app)| {
        let moved = app["moved"].as_object().cloned().unwrap_or_default();
        moved.into_iter().filter_map(move |(from, one)| {
            let word = if one["permanent"] == true {
                "permanent"
            } else {
                "temporary"
            };
            Some(format!(
                "moved={name} {from} {} {word}",
                one["to"].as_str()?
            ))
        })
    }));
    lines.extend(apps.iter().flat_map(|(page, app)| {
        let shown = app["shown"].as_array().cloned().unwrap_or_default();
        shown
            .into_iter()
            .filter_map(move |name| Some(format!("shown={page} {}", name.as_str()?)))
    }));
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["measured"] == true)
            .map(|(name, _)| format!("measured={name}")),
    );
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["audience"] == true)
            .map(|(name, _)| format!("audience={name}")),
    );
    lines.extend(
        apps.iter().flat_map(|(name, app)| {
            redirects(app).map(move |one| format!("redirect={name} {one}"))
        }),
    );
    lines.extend(
        apps.iter()
            .filter_map(|(name, app)| Some((name, app["borrowed"].as_object()?)))
            .flat_map(|(name, owners)| owners.iter().map(move |one| (name, one)))
            .filter_map(|(name, (owner, names))| {
                let names = names.as_object()?.iter();
                let names: Vec<String> = names
                    .filter_map(|(to, from)| Some(format!("{}={to}", from.as_str()?)))
                    .collect();
                Some(format!("borrowed={name} {owner} {}", names.join(",")))
            }),
    );
    lines.extend(
        apps.iter()
            .filter(|(_, app)| app["protected"] == true)
            .map(|(name, _)| format!("protected={name}")),
    );
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let labels = labels_of(app);
        (!labels.is_empty()).then(|| format!("labels={name} {}", labels.join(",")))
    }));
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let minutes = app["sleep"]["minutes"].as_u64()?;
        Some(format!("sleep={name} {minutes}"))
    }));
    lines.extend(
        apps.iter()
            .filter_map(|(name, app)| Some((name, app["mounted"].as_object()?)))
            .flat_map(|(name, mounted)| {
                mounted.iter().filter_map(move |(owner, folder)| {
                    Some(format!("mounted={name} {owner} {}", folder.as_str()?))
                })
            }),
    );
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let database = app["attached"].as_str()?;
        Some(format!("attached={name} {database}"))
    }));
    lines.extend(
        apps.iter()
            .filter_map(|(name, app)| Some((name, app["hooks"].as_object()?)))
            .flat_map(|(name, hooks)| {
                hooks
                    .keys()
                    .map(move |label| format!("hook={name} {label}"))
            }),
    );
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let given = app["recipe"].as_object()?;
        let told = given
            .iter()
            .filter_map(|(setting, value)| Some(format!(" {setting}={}", value.as_str()?)));
        Some(format!("recipe={name}{}", told.collect::<String>()))
    }));
    if let Some(readers) = readers {
        let told = apps
            .iter()
            .filter_map(|(name, app)| told_reader(name, app, readers));
        lines.extend(told.flatten());
    }
    let pushed = || apps.iter().filter(|(_, app)| app["source"] == PUSHED);
    lines.extend(pushed().filter_map(|(name, app)| {
        let branch = app["branch"].as_str()?;
        Some(format!("push={name} {branch}"))
    }));
    lines.extend(
        pushed()
            .filter_map(|(name, app)| Some((name, app["keys"].as_object()?)))
            .flat_map(|(name, keys)| {
                keys.iter().filter_map(move |(label, key)| {
                    let (kind, _) = key.as_str()?.split_once(' ')?;
                    Some(format!("key={name} {label} {kind}"))
                })
            }),
    );
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let (body, seconds) = (
            app["proxy"]["body"].as_u64()?,
            app["proxy"]["seconds"].as_u64()?,
        );
        Some(format!("proxy={name} {body} {seconds}"))
    }));
    lines.extend(
        apps.iter()
            .filter_map(|(name, app)| Some((name, app["headers"].as_object()?)))
            .flat_map(|(name, headers)| {
                headers.iter().filter_map(move |(header, value)| {
                    Some(format!("header={name} {header} {}", value.as_str()?))
                })
            }),
    );
    for when in ["before", "after"] {
        lines.extend(apps.iter().filter_map(|(name, app)| {
            let script = app[when].as_str()?;
            Some(format!("{when}={name} {script}"))
        }));
    }
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let notice = app["maintenance"].as_str()?;
        Some(format!("maintenance={name} {notice}").trim_end().into())
    }));
    lines.extend(apps.iter().filter_map(|(name, app)| {
        let rate = app["limit"].as_u64()?;
        Some(format!("limit={name} {rate}"))
    }));
    lines.extend(apps.iter().flat_map(|(name, app)| {
        let refused = app["refused"].as_array().cloned().unwrap_or_default();
        let line = |one: &Value| Some(format!("refused={name} {}", one.as_str()?));
        refused.iter().filter_map(line).collect::<Vec<_>>()
    }));
    if let Ok(status) = fs::read_to_string(file.with_file_name("status")) {
        lines.push(format!("status={}", status.trim()));
    }
    Ok(lines.join("\n"))
}

fn keep(f: &mut fmt::Formatter<'_>, data: Option<&str>) -> fmt::Result {
    data.map_or(Ok(()), |path| write!(f, " {path}"))
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Together { name, changes } => {
                write!(f, "together {name}")?;
                changes
                    .iter()
                    .try_for_each(|change| write!(f, " + {change}"))
            }
            Self::Remove(name) => write!(f, "remove {name}"),
            Self::Update(name) => write!(f, "update {name}"),
            Self::Route {
                name,
                domain,
                is_public,
            } => {
                let reach = if *is_public { "public" } else { "private" };
                write!(f, "route {name} {domain} {reach}")
            }
            Self::Unroute {
                name,
                is_unrouted: true,
            } => write!(f, "unroute {name}"),
            Self::Unroute { name, .. } => write!(f, "route {name} {USUAL_ADDRESS}"),
            Self::Redirect {
                name,
                domain,
                is_sent,
            } => {
                let word = if *is_sent { "redirect" } else { "unredirect" };
                write!(f, "{word} {name} {domain}")
            }
            Self::Group(name) => write!(f, "create group {name}"),
            Self::StatusPage(name) => write!(f, "create status {name}"),
            Self::Portal(name) => write!(f, "create portal {name}"),
            Self::Link {
                name,
                address,
                groups,
            } => {
                write!(f, "create link {name} {address}")?;
                if groups.is_empty() {
                    return Ok(());
                }
                write!(f, " for {}", groups.join(","))
            }
            Self::Signal {
                name,
                every,
                digest,
            } => write!(f, "create signal {name} {every} {digest}"),
            Self::Relay {
                name,
                domain,
                device,
                is_secure,
            } => {
                let how = if *is_secure { "https" } else { "http" };
                write!(f, "create relay {name} {domain} {device} {how}")
            }
            Self::Uplink {
                name,
                endpoint,
                key,
                address,
            } => write!(f, "create uplink {name} {endpoint} {key} {address}"),
            Self::Device { name, key } => write!(f, "create device {name} {key}"),
            Self::Unit { name, unit } => write!(f, "create unit {name} {unit}"),
            Self::Watch { name, address } => write!(f, "create watch {name} {address}"),
            Self::Announce {
                page,
                name,
                is_shown,
            } => {
                let word = if *is_shown { "announce" } else { "withdraw" };
                write!(f, "{word} {page} {name}")
            }
            Self::Share {
                group,
                name,
                is_shared,
            } => {
                let word = if *is_shared { "share" } else { "unshare" };
                write!(f, "{word} {group} {name}")
            }
            Self::Join {
                name,
                is_joined,
                groups,
            } => {
                write!(f, "{} {name}", if *is_joined { "join" } else { "leave" })?;
                if groups.is_empty() {
                    return Ok(());
                }
                write!(f, " for {}", groups.join(","))
            }
            Self::Schedule { name, script, pace } => match pace {
                Some(pace) => write!(f, "schedule {name} {script} {pace}"),
                None => write!(f, "unschedule {name} {script}"),
            },
            Self::Suspend {
                name,
                script,
                is_suspended,
            } => {
                let word = if *is_suspended { "suspend" } else { "resume" };
                write!(f, "{word} {name} {script}")
            }
            Self::Previews { name, is_on } => {
                write!(f, "previews {name} {}", if *is_on { "on" } else { "off" })
            }
            Self::Stages { name, plan } => match plan {
                Some(plan) => write!(f, "stages {name} {plan}"),
                None => write!(f, "stages {name} off"),
            },
            Self::Pages { name, minutes } => match minutes {
                Some(minutes) => write!(f, "pages {name} {minutes}"),
                None => write!(f, "pages {name} off"),
            },
            Self::Copies { name, kept } => match kept {
                Some(kept) => write!(f, "copies {name} {} {}", kept.seconds, kept.paths.join(" ")),
                None => write!(f, "copies {name} off"),
            },
            Self::Images { name, sizes } => match sizes {
                Some(sizes) => write!(f, "images {name} {sizes}"),
                None => write!(f, "images {name} off"),
            },
            Self::Follow { name, is_followed } => {
                write!(f, "{} {name}", if *is_followed { "follow" } else { "hold" })
            }
            Self::Recipe { name, given } => {
                write!(f, "recipe {name}")?;
                if given.is_empty() {
                    return f.write_str(" usual");
                }
                given
                    .iter()
                    .try_for_each(|(setting, value)| write!(f, " {setting}={value}"))
            }
            Self::Hook {
                name,
                label,
                digest,
            } => match digest {
                Some(digest) => write!(f, "hook {name} {label} {digest}"),
                None => write!(f, "unhook {name} {label}"),
            },
            Self::Mesh(address) => write!(f, "create {MESH} {address}"),
            Self::Peer {
                host,
                key,
                address,
                endpoint,
            } => {
                let endpoint = endpoint.as_deref().unwrap_or("-");
                write!(f, "peer {host} {key} {address} {endpoint}")
            }
            Self::Part(host) => write!(f, "part {host}"),
            Self::Serve {
                name,
                host,
                is_served,
            } => {
                let verb = if *is_served { "serve" } else { "unserve" };
                write!(f, "{verb} {name} {host}")
            }
            Self::Reach {
                name,
                variable,
                place,
            } => match place {
                Some((service, host, port)) => {
                    write!(f, "reach {name} {variable} {service} {host} {port}")
                }
                None => write!(f, "unreach {name} {variable}"),
            },
            Self::Borrow { name, owner, names } if names.is_empty() => {
                write!(f, "unborrow {name} {owner}")
            }
            Self::Borrow { name, owner, names } => {
                let names: Vec<String> = names
                    .iter()
                    .map(|(from, to)| format!("{from}={to}"))
                    .collect();
                write!(f, "borrow {name} {owner} {}", names.join(","))
            }
            Self::Protect { name, is_protected } => {
                let verb = if *is_protected {
                    "protect"
                } else {
                    "unprotect"
                };
                write!(f, "{verb} {name}")
            }
            Self::Label { name, labels } if labels.is_empty() => write!(f, "label {name} none"),
            Self::Label { name, labels } => write!(f, "label {name} {}", labels.join(",")),
            Self::Attach { name, database } => match database {
                Some(database) => write!(f, "attach {name} {database}"),
                None => write!(f, "detach {name}"),
            },
            Self::Mount {
                name,
                owner,
                folder,
            } => match folder {
                Some(folder) => write!(f, "mount {name} {owner} {folder}"),
                None => write!(f, "unmount {name} {owner}"),
            },
            Self::Sleep { name, minutes } => match minutes {
                Some(minutes) => write!(f, "sleep {name} {minutes}"),
                None => write!(f, "sleep {name} off"),
            },
            Self::Key { name, label, key } => match key {
                Some(key) => write!(f, "key {name} {label} {key}"),
                None => write!(f, "unkey {name} {label}"),
            },
            Self::Proxy { name, bounds } => match bounds {
                Some((body, seconds)) => write!(f, "proxy {name} {body} {seconds}"),
                None => write!(f, "proxy {name} none"),
            },
            Self::Header {
                name,
                header,
                value,
            } => match value {
                Some(value) => write!(f, "header {name} {header} {value}"),
                None => write!(f, "unheader {name} {header}"),
            },
            Self::Before { name, script } => {
                write!(f, "before {name} {}", script.as_deref().unwrap_or("none"))
            }
            Self::After { name, script } => {
                write!(f, "after {name} {}", script.as_deref().unwrap_or("none"))
            }
            Self::Maintain { name, notice } => match notice.as_deref() {
                None => write!(f, "maintain {name} off"),
                Some("") => write!(f, "maintain {name} on"),
                Some(notice) => write!(f, "maintain {name} on {notice}"),
            },
            Self::Forward { name, from, to } => match to {
                Some((to, true)) => write!(f, "forward {name} {from} {to} permanent"),
                Some((to, false)) => write!(f, "forward {name} {from} {to} temporary"),
                None => write!(f, "unforward {name} {from}"),
            },
            Self::Audience { name, is_followed } => {
                let word = if *is_followed { "on" } else { "off" };
                write!(f, "audience {name} {word}")
            }
            Self::Cache {
                name,
                path,
                seconds,
            } => match seconds {
                Some(delay) => write!(f, "cache {name} {path} {delay}"),
                None => write!(f, "uncache {name} {path}"),
            },
            Self::Path { name, path, answer } => match answer {
                Some(one) => {
                    let strip = if one.is_stripped { " strip" } else { "" };
                    let open = if one.is_opened { " public" } else { "" };
                    write!(f, "path {name} {path} {}{strip}{open}", one.target)
                }
                None => write!(f, "unpath {name} {path}"),
            },
            Self::Indicate {
                name,
                label,
                figure,
            } => match figure {
                Some(figure) => write!(f, "indicate {name} {label} {figure}"),
                None => write!(f, "unindicate {name} {label}"),
            },
            Self::Rule { name, label, rule } => match rule {
                Some(rule) => write!(f, "rule {name} {label} {rule}"),
                None => write!(f, "unrule {name} {label}"),
            },
            Self::Admit { name, path } => match path {
                Some(path) => write!(f, "welcome {name} {path}"),
                None => write!(f, "unwelcome {name}"),
            },
            Self::Scrape { name, path } => match path {
                Some(path) => write!(f, "scrape {name} {path}"),
                None => write!(f, "unscrape {name}"),
            },
            Self::Connect {
                name,
                share,
                folder,
            } => match folder {
                Some(folder) => write!(f, "connect {name} {share} {folder}"),
                None => write!(f, "disconnect {name} {share}"),
            },
            Self::Purge(name) => write!(f, "purge {name}"),
            Self::Reader { name, is_made } => {
                write!(f, "reader {name} {}", if *is_made { "new" } else { "none" })
            }
            Self::Trust { name, key } => match key {
                Some(key) => write!(f, "trust {name} {key}"),
                None => write!(f, "distrust {name}"),
            },
            Self::Vouch { name, is_asked } => {
                write!(f, "vouch {name} {}", if *is_asked { "on" } else { "off" })
            }
            Self::Measure { name, is_measured } => {
                let word = if *is_measured { "on" } else { "off" };
                write!(f, "measure {name} {word}")
            }
            Self::Limit { name, rate } => match rate {
                Some(rate) => write!(f, "limit {name} {rate}"),
                None => write!(f, "limit {name} none"),
            },
            Self::Visitor {
                name,
                address,
                is_refused,
            } => {
                let word = if *is_refused { "refuse" } else { "admit" };
                write!(f, "{word} {name} {address}")
            }
            Self::Port { number, is_open } => {
                write!(f, "{} {number}", if *is_open { "open" } else { "close" })
            }
            Self::Warn { rule, is_on } => {
                write!(f, "warn {rule} {}", if *is_on { "on" } else { "off" })
            }
            Self::Use { role, tool } => write!(f, "use {role} {tool}"),
            Self::Database(name) => write!(f, "create database {name}"),
            Self::MariaDb(name) => write!(f, "create database {name} {MARIADB}"),
            Self::Image {
                name,
                image,
                port,
                data,
                memory,
            } => {
                write!(f, "create image {name} {image} {port}")?;
                keep(f, data.as_deref())?;
                memory.map_or(Ok(()), |size| write!(f, " {MEMORY}{size}"))
            }
            Self::Dockerfile {
                name,
                source,
                branch,
                port,
                data,
            } => {
                write!(f, "create dockerfile {name} {source} {branch} {port}")?;
                keep(f, data.as_deref())
            }
            Self::Compose {
                name,
                source,
                branch,
                entry,
                port,
            } => write!(f, "create compose {name} {source} {branch} {entry} {port}"),
            Self::Application {
                kind,
                name,
                source,
                branch,
                database,
                cache,
            } => {
                write!(f, "create {} {name} {source} {branch}", kind.word())?;
                if *database {
                    f.write_str(" database")?;
                }
                if *cache {
                    f.write_str(" cache")?;
                }
                Ok(())
            }
        }
    }
}
