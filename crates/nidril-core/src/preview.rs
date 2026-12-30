//! One throwaway copy per pull request, with nothing of production in it.

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Preview {
    pub pull_request: u64,
    pub namespace: String,
    pub route: String,
    /// The secrets its build may read.
    pub secrets: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    Quota,
}

/// `preview_secrets` are the only ones ever given, and never to a fork.
pub fn open(
    project: &str,
    pull_request: u64,
    from_fork: bool,
    preview_secrets: &[String],
    running: usize,
    quota: usize,
) -> Result<Preview, Refused> {
    if running >= quota {
        return Err(Refused::Quota);
    }
    let namespace = format!("{project}-pr-{pull_request}");
    Ok(Preview {
        pull_request,
        route: format!("{namespace}.preview"),
        namespace,
        secrets: if from_fork {
            Vec::new()
        } else {
            preview_secrets.to_vec()
        },
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Resource {
    pub name: String,
    /// The pull request it was made for. `None`: it belongs to someone else.
    pub preview_of: Option<u64>,
    pub shared: bool,
}

/// What closing a pull request removes.
pub fn removable(resources: &[Resource], pull_request: u64) -> Vec<&str> {
    resources
        .iter()
        .filter(|r| r.preview_of == Some(pull_request) && !r.shared)
        .map(|r| r.name.as_str())
        .collect()
}
