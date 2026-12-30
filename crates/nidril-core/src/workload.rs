//! What may run where. Anything not declared as supported is refused.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Runtime {
    Static,
    Systemd,
    Oci,
    Compose,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Web,
    Private,
    Worker,
    Cron,
    NoIngress,
}

#[derive(Clone, Debug)]
pub struct Workload {
    pub kind: Kind,
    pub runtime: Runtime,
    pub domain: Option<String>,
    pub privileged: bool,
    pub host_network: bool,
    /// Paths of the host mounted in the workload.
    pub host_paths: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    Unsupported(Runtime),
    DomainNotAllowed(Kind),
    Privileged,
    HostNetwork,
    HostPath(String),
}

/// Every reason at once. The same rules for templates and hand written files.
pub fn check(workload: &Workload, supported: &[Runtime]) -> Result<(), Vec<Refused>> {
    let mut refused = Vec::new();
    if !supported.contains(&workload.runtime) {
        refused.push(Refused::Unsupported(workload.runtime));
    }
    if workload.domain.is_some() && workload.kind != Kind::Web {
        refused.push(Refused::DomainNotAllowed(workload.kind));
    }
    if workload.privileged {
        refused.push(Refused::Privileged);
    }
    if workload.host_network {
        refused.push(Refused::HostNetwork);
    }
    // A host path gives the workload what its owner can do, the Docker socket
    // most of all.
    refused.extend(workload.host_paths.iter().cloned().map(Refused::HostPath));
    if refused.is_empty() {
        Ok(())
    } else {
        Err(refused)
    }
}
