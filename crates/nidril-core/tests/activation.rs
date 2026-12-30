use nidril_core::activation::{plan, Blocker, Evaluation};

#[test]
fn a_failed_evaluation_an_unlocked_input_or_a_strange_cache_stops_the_plan() {
    let good = Evaluation {
        succeeded: true,
        inputs: vec![("nixpkgs".into(), Some("abc".into()))],
        caches: vec!["cache.nixos.org".into()],
    };
    let trusted = ["cache.nixos.org"];
    assert_eq!(plan(&good, &trusted), Ok(()));
    let mut failed = good.clone();
    failed.succeeded = false;
    assert_eq!(plan(&failed, &trusted), Err(vec![Blocker::Evaluation]));
    let mut unlocked = good.clone();
    unlocked.inputs.push(("extra".into(), None));
    assert_eq!(
        plan(&unlocked, &trusted),
        Err(vec![Blocker::Unlocked("extra".into())])
    );
    let mut strange = good;
    strange.caches.push("elsewhere".into());
    assert_eq!(
        plan(&strange, &trusted),
        Err(vec![Blocker::Cache("elsewhere".into())])
    );
}
