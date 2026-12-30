//! What a service may use, and what happens when it takes more.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limit {
    pub cpu_millis: u64,
    pub memory_mb: u64,
    pub gpus: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    Within,
    /// Cut off from its neighbours until a person looks.
    Isolate,
}

pub fn judge(limit: Limit, cpu_millis: u64, memory_mb: u64) -> Verdict {
    if cpu_millis > limit.cpu_millis || memory_mb > limit.memory_mb {
        Verdict::Isolate
    } else {
        Verdict::Within
    }
}

/// The hosts with enough GPUs, or why none has: never a silent start without.
pub fn gpu_hosts<'a>(limit: Limit, hosts: &[(&'a str, u32)]) -> Result<Vec<&'a str>, String> {
    let fitting: Vec<&str> = hosts
        .iter()
        .filter(|(_, gpus)| *gpus >= limit.gpus)
        .map(|(name, _)| *name)
        .collect();
    if fitting.is_empty() {
        Err(format!("no compatible host offers {} GPU(s)", limit.gpus))
    } else {
        Ok(fitting)
    }
}
