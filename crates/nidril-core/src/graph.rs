//! Declared dependencies between services of one environment.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GraphError {
    Duplicate(String),
    Unknown(String),
    Cycle(Vec<String>),
    InUse { service: String, by: Vec<String> },
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(name) => write!(f, "service declared twice: {name}"),
            Self::Unknown(name) => write!(f, "unknown service: {name}"),
            Self::Cycle(path) => write!(f, "dependency cycle: {}", path.join(" -> ")),
            Self::InUse { service, by } => {
                write!(f, "{service} is still needed by: {}", by.join(", "))
            }
        }
    }
}
impl std::error::Error for GraphError {}

#[derive(Clone, Debug, Default)]
pub struct Graph {
    needs: BTreeMap<String, BTreeSet<String>>,
}

impl Graph {
    pub fn declare<I>(&mut self, service: &str, needs: I) -> Result<(), GraphError>
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        if self.needs.contains_key(service) {
            return Err(GraphError::Duplicate(service.into()));
        }
        let needs = needs.into_iter().map(Into::into).collect();
        self.needs.insert(service.into(), needs);
        Ok(())
    }

    /// Every service after the services it needs. The order is deterministic.
    pub fn start_order(&self) -> Result<Vec<String>, GraphError> {
        let mut order = Vec::new();
        let mut done = BTreeSet::new();
        for service in self.needs.keys() {
            self.visit(service, &mut Vec::new(), &mut done, &mut order)?;
        }
        Ok(order)
    }

    fn visit<'a>(
        &'a self,
        service: &'a str,
        path: &mut Vec<&'a str>,
        done: &mut BTreeSet<&'a str>,
        order: &mut Vec<String>,
    ) -> Result<(), GraphError> {
        if done.contains(service) {
            return Ok(());
        }
        if let Some(start) = path.iter().position(|seen| *seen == service) {
            let mut cycle: Vec<String> = path[start..].iter().map(|s| s.to_string()).collect();
            cycle.push(service.into());
            return Err(GraphError::Cycle(cycle));
        }
        let needs = self
            .needs
            .get(service)
            .ok_or_else(|| GraphError::Unknown(service.into()))?;
        path.push(service);
        for need in needs {
            self.visit(need, path, done, order)?;
        }
        path.pop();
        done.insert(service);
        order.push(service.into());
        Ok(())
    }

    /// Remove a service from the graph. A service still needed stays.
    pub fn archive(&mut self, service: &str) -> Result<(), GraphError> {
        if !self.needs.contains_key(service) {
            return Err(GraphError::Unknown(service.into()));
        }
        let by: Vec<String> = self
            .needs
            .iter()
            .filter(|(name, needs)| *name != service && needs.contains(service))
            .map(|(name, _)| name.clone())
            .collect();
        if !by.is_empty() {
            return Err(GraphError::InUse {
                service: service.into(),
                by,
            });
        }
        self.needs.remove(service);
        Ok(())
    }
}
