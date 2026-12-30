//! An operator's side of the API: one call, one connection, mutual TLS.

use crate::{agent, AgentError};
use rustls::{pki_types::ServerName, ClientConfig};
use std::{net::SocketAddr, sync::Arc};

/// Lists are longer than anything an agent is sent.
const MAX_REPLY: usize = 1024 * 1024;

pub struct Operator {
    address: SocketAddr,
    name: ServerName<'static>,
    tls: Arc<ClientConfig>,
}

impl Operator {
    pub fn new(
        address: SocketAddr,
        controller_name: &str,
        tls: ClientConfig,
    ) -> Result<Self, AgentError> {
        let name =
            ServerName::try_from(controller_name.to_string()).map_err(|_| AgentError::BadName)?;
        Ok(Self {
            address,
            name,
            tls: Arc::new(tls),
        })
    }

    /// Returns the HTTP status and the JSON body. A call is a plain word.
    pub fn call(&self, call: &str, body: &str) -> Result<(u16, String), AgentError> {
        if !call.bytes().all(|b| b.is_ascii_lowercase()) {
            return Err(AgentError::BadName);
        }
        let path = format!("/api/{call}");
        agent::exchange(
            self.address,
            &self.name,
            self.tls.clone(),
            &path,
            body,
            MAX_REPLY,
        )
    }
}
