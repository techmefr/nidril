//! What a project operator sees, and how long their session lasts.

#[derive(Clone, Debug)]
pub struct Workload {
    pub project: String,
    pub name: String,
    pub host: String,
    pub variables: Vec<(String, String, bool)>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct View {
    pub name: String,
    /// Sensitive values are masked; the host is not part of the view.
    pub variables: Vec<(String, String)>,
}

pub fn view(workloads: &[Workload], project: &str) -> Vec<View> {
    workloads
        .iter()
        .filter(|w| w.project == project)
        .map(|w| View {
            name: w.name.clone(),
            variables: w
                .variables
                .iter()
                .map(|(name, value, sensitive)| {
                    let shown = if *sensitive { "********" } else { value };
                    (name.clone(), shown.to_string())
                })
                .collect(),
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub struct Session {
    pub expires_at: u64,
    pub token_revoked: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    Workload,
    Host,
}

/// A project session never reaches the host itself.
pub fn may_open(session: Session, target: Target, now: u64) -> bool {
    target == Target::Workload && !session.token_revoked && now < session.expires_at
}
