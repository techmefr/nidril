//! Steps with dependencies. A failure stops what needs it, unless the step says
//! otherwise.

use crate::graph::{Graph, GraphError};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Step {
    pub name: String,
    pub needs: Vec<String>,
    /// Shown in the plan: what needs this step runs even if it fails.
    pub optional: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Succeeded,
    Failed,
    Skipped,
}

/// Refused before anything runs: a cycle, a double or an unknown dependency.
pub fn run(
    steps: &[Step],
    mut execute: impl FnMut(&str) -> bool,
) -> Result<BTreeMap<String, Outcome>, GraphError> {
    let mut graph = Graph::default();
    for step in steps {
        graph.declare(&step.name, step.needs.clone())?;
    }
    let order = graph.start_order()?;
    let by_name: BTreeMap<&str, &Step> = steps.iter().map(|s| (s.name.as_str(), s)).collect();
    let mut done: BTreeMap<String, Outcome> = BTreeMap::new();
    for name in order {
        let step = by_name[name.as_str()];
        let blocked = step.needs.iter().any(|need| {
            done[need] == Outcome::Skipped
                || (done[need] == Outcome::Failed && !by_name[need.as_str()].optional)
        });
        let outcome = if blocked {
            Outcome::Skipped
        } else if execute(&name) {
            Outcome::Succeeded
        } else {
            Outcome::Failed
        };
        done.insert(name, outcome);
    }
    Ok(done)
}
