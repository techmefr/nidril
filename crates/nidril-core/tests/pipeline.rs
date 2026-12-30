use nidril_core::{
    graph::GraphError,
    pipeline::{run, Outcome, Step},
};

fn step(name: &str, needs: &[&str], optional: bool) -> Step {
    Step {
        name: name.into(),
        needs: needs.iter().map(|n| n.to_string()).collect(),
        optional,
    }
}

#[test]
fn a_cycle_runs_nothing() {
    let mut ran = 0;
    let steps = [step("a", &["b"], false), step("b", &["a"], false)];
    let refused = run(&steps, |_| {
        ran += 1;
        true
    });
    assert!(matches!(refused, Err(GraphError::Cycle(_))));
    assert_eq!(ran, 0);
}

#[test]
fn a_failed_step_blocks_what_needs_it_unless_it_is_optional() {
    let steps = [
        step("build", &[], false),
        step("lint", &[], true),
        step("test", &["build", "lint"], false),
        step("deploy", &["test"], false),
    ];
    let mut ran = Vec::new();
    let done = run(&steps, |name| {
        ran.push(name.to_string());
        name != "lint" && name != "test"
    })
    .unwrap();
    assert_eq!(done["test"], Outcome::Failed);
    assert_eq!(done["deploy"], Outcome::Skipped);
    assert_eq!(ran, ["build", "lint", "test"]);
}
