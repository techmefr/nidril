//! Controller and agent over mutual TLS. Agents call out and long-poll; the
//! controller never connects to them.

mod agent;
mod console;
mod controller;
mod inventory;
mod mcp;
mod networks;
mod operator;
mod together;
mod wire;

pub use agent::{execute, Agent, AgentError, Refused};
pub use console::serve_console;
pub use controller::{Caller, Controller, ControllerError, Place, Seen};
pub use mcp::{mcp_message, Call};
pub use networks::is_list as is_network_list;
pub use operator::Operator;
pub use together::{publish_together, Patience};
