//! Routes, records and reachability: a refused change leaves what works alone.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default)]
pub struct Network {
    routes: BTreeMap<String, String>,
    records: BTreeMap<String, String>,
    links: BTreeSet<(String, String)>,
}

impl Network {
    /// An invalid configuration leaves the previous route serving.
    pub fn route(&mut self, domain: &str, upstream: &str) -> bool {
        let valid = !domain.is_empty()
            && upstream
                .rsplit_once(':')
                .is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok());
        if valid {
            self.routes.insert(domain.into(), upstream.into());
        }
        valid
    }

    pub fn upstream(&self, domain: &str) -> Option<&str> {
        self.routes.get(domain).map(String::as_str)
    }

    pub fn allow(&mut self, from: &str, to: &str) {
        self.links.insert((from.into(), to.into()));
    }

    /// One environment reaches its own services; another only by rule.
    pub fn reaches(&self, from: (&str, &str), to: (&str, &str)) -> bool {
        from.0 == to.0
            || self.links.contains(&(
                format!("{}/{}", from.0, from.1),
                format!("{}/{}", to.0, to.1),
            ))
    }

    /// A deployment has no way to the records: it takes none of them.
    pub fn deployed(&mut self, domain: &str, upstream: &str) -> bool {
        self.route(domain, upstream)
    }

    pub fn change_records(&mut self, plan: &[(String, String)], approved: bool) -> bool {
        if approved {
            self.records.extend(plan.iter().cloned());
        }
        approved
    }

    pub fn records(&self) -> &BTreeMap<String, String> {
        &self.records
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Exposure {
    pub public: bool,
    pub tls_required: bool,
    pub firewall_on: bool,
    pub certificate_problem: bool,
}

/// A failed certificate is reported and loosens nothing.
pub fn expose(public_ports: bool, certificate_issued: bool) -> Exposure {
    Exposure {
        public: public_ports && certificate_issued,
        tls_required: true,
        firewall_on: true,
        certificate_problem: public_ports && !certificate_issued,
    }
}
