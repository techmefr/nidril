use nidril_core::manifest::{Manifest, Refused, State};

fn manifest(kind: &str, based_on: u64, spec: &str) -> Manifest {
    Manifest {
        kind: kind.into(),
        name: "blog".into(),
        based_on,
        spec: spec.into(),
    }
}

#[test]
fn an_unknown_or_stale_manifest_is_refused_and_a_plan_changes_nothing() {
    let mut state = State::default();
    assert_eq!(state.apply(&manifest("service", 0, "v1")), Ok(1));
    let before = state.clone();
    assert_eq!(state.plan(&manifest("service", 1, "v2")), Ok(true));
    assert_eq!(state.plan(&manifest("service", 1, "v1")), Ok(false));
    assert_eq!(state, before);
    assert_eq!(
        state.apply(&manifest("cluster", 1, "v2")),
        Err(Refused::UnknownKind)
    );
    assert_eq!(
        state.apply(&manifest("service", 0, "v2")),
        Err(Refused::Conflict { current: 1 })
    );
    assert_eq!(state, before);
}
