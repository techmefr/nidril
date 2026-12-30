//! Controller and agent over mutual TLS. Agents call out and long-poll; the
//! controller never connects to them.

mod agent;
mod controller;
mod inventory;
mod operator;
mod wire;

pub use agent::{execute, Agent, AgentError, Refused};
pub use operator::Operator;
pub use controller::{Caller, Controller, ControllerError, Place, Seen};
