//! From an authenticated event to a release checked over HTTP. The build only
//! ever sees commits of the approved branch, and a release that is not served
//! as expected is rolled back.

mod artifact;
mod build;
mod check;
mod config;
pub mod detect;
mod events;
mod pipeline;
mod server;

pub use config::{Config, Secrets};
pub use events::{Event, Rejected};
pub use pipeline::{Publisher, RELEASE_FILE};
pub use server::serve;

pub type Outcome<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn digest(bytes: &[u8]) -> String {
    let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, bytes);
    hex(digest.as_ref())
}
