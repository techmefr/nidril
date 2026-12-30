//! Which host can take a workload, and why the others cannot.

#[derive(Clone, Debug)]
pub struct Host {
    pub name: String,
    pub zone: String,
    pub online: bool,
    pub draining: bool,
    pub free_memory: u64,
    pub gpus: u32,
    pub runtimes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Needs {
    pub memory: u64,
    pub gpus: u32,
    pub runtime: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cause {
    Offline,
    Draining,
    Memory,
    Gpu,
    Runtime,
}

pub fn causes(host: &Host, needs: &Needs) -> Vec<Cause> {
    [
        (!host.online, Cause::Offline),
        (host.draining, Cause::Draining),
        (host.free_memory < needs.memory, Cause::Memory),
        (host.gpus < needs.gpus, Cause::Gpu),
        (!host.runtimes.contains(&needs.runtime), Cause::Runtime),
    ]
    .into_iter()
    .filter_map(|(holds, cause)| holds.then_some(cause))
    .collect()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NoRoom {
    pub causes: Vec<(String, Vec<Cause>)>,
}

/// One host per replica, each in its own zone, or nothing at all.
pub fn spread<'a>(
    hosts: &'a [Host],
    needs: &Needs,
    replicas: usize,
) -> Result<Vec<&'a str>, NoRoom> {
    let mut chosen: Vec<&Host> = Vec::new();
    for host in hosts {
        if chosen.len() < replicas
            && causes(host, needs).is_empty()
            && chosen.iter().all(|other| other.zone != host.zone)
        {
            chosen.push(host);
        }
    }
    if chosen.len() < replicas {
        return Err(NoRoom {
            causes: hosts
                .iter()
                .map(|host| (host.name.clone(), causes(host, needs)))
                .collect(),
        });
    }
    Ok(chosen.iter().map(|host| host.name.as_str()).collect())
}
