//! Which service answers on which host and port.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    PortTaken(u16),
    PrivateService,
}

#[derive(Debug, Default)]
pub struct Routes {
    ports: BTreeMap<(String, u16), String>,
    published: BTreeSet<String>,
}

impl Routes {
    pub fn reserve(&mut self, host: &str, port: u16, service: &str) -> Result<(), Refused> {
        let taken = self
            .ports
            .entry((host.into(), port))
            .or_insert_with(|| service.into());
        if taken == service {
            Ok(())
        } else {
            Err(Refused::PortTaken(port))
        }
    }

    /// Publishing is always a choice: a service declared private needs it said.
    pub fn publish(
        &mut self,
        service: &str,
        private: bool,
        confirmed: bool,
    ) -> Result<(), Refused> {
        if private && !confirmed {
            return Err(Refused::PrivateService);
        }
        self.published.insert(service.into());
        Ok(())
    }

    pub fn is_public(&self, service: &str) -> bool {
        self.published.contains(service)
    }
}

/// The certificates that no longer hold at `now`.
pub fn expired(certificates: &[(String, u64)], now: u64) -> Vec<&str> {
    certificates
        .iter()
        .filter(|(_, not_after)| *not_after <= now)
        .map(|(name, _)| name.as_str())
        .collect()
}
