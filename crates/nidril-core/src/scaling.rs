//! How many replicas, without chasing every spike.

#[derive(Clone, Copy, Debug)]
pub struct Policy {
    pub min: u32,
    pub max: u32,
    /// Above this load one replica is added, below `low` one is removed.
    pub high: u32,
    pub low: u32,
    /// No second change before this many seconds.
    pub cooldown: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Scaler {
    pub replicas: u32,
    changed_at: Option<u64>,
}

impl Scaler {
    pub fn starting_with(replicas: u32) -> Self {
        Self {
            replicas,
            changed_at: None,
        }
    }

    pub fn observe(&mut self, policy: Policy, load: u32, now: u64) -> u32 {
        let wanted = if load > policy.high {
            self.replicas.saturating_add(1)
        } else if load < policy.low {
            self.replicas.saturating_sub(1)
        } else {
            self.replicas
        }
        .clamp(policy.min, policy.max);
        let settled = self
            .changed_at
            .is_none_or(|at| now.saturating_sub(at) >= policy.cooldown);
        if wanted != self.replicas && settled {
            self.replicas = wanted;
            self.changed_at = Some(now);
        }
        self.replicas
    }
}
