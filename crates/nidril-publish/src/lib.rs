//! From an authenticated event to a release checked over HTTP. The build only
//! ever sees commits of the approved branch, and a release that is not served
//! as expected is rolled back.

mod access;
mod adopt;
mod artifact;
mod build;
mod builds;
mod check;
mod config;
mod copies;
pub mod detect;
mod ends;
mod events;
mod freeze;
pub mod ondemand;
mod pages;
mod pipeline;
mod progress;
mod pushed;
mod secrets_import;
mod server;
mod signals;
mod stages;
mod statuses;
mod tasks;

pub use access::{Access, LINK_HOURS, TOKEN_DAYS};
pub use config::{After, Before, Config, Copies, Pages, Previews, Probe, Secrets, Stages};
pub use events::{Event, Rejected};
pub use freeze::Freeze;
pub use pipeline::{Publisher, RELEASE_FILE};
pub use secrets_import::import_secrets;
pub use server::serve;
pub use signals::{serve_signals, Expected, Signals};

pub type Outcome<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn digest(bytes: &[u8]) -> String {
    let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, bytes);
    hex(digest.as_ref())
}
