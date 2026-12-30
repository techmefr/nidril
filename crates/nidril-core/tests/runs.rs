use nidril_core::runs::{replay, shown, Run};
use std::collections::BTreeMap;

#[test]
fn a_run_is_replayed_with_its_own_version_and_its_output_is_filtered() {
    let definitions: BTreeMap<(String, u32), String> = [
        (("prune".to_string(), 1), "keep 3".to_string()),
        (("prune".to_string(), 2), "keep 1".to_string()),
    ]
    .into();
    let run = Run {
        script: "prune".into(),
        version: 1,
        parameters: [("days".to_string(), "7".to_string())].into(),
    };
    assert_eq!(replay(&run, &definitions), Some("keep 3"));
    assert_eq!(replay(&run.clone(), &definitions), Some("keep 3"));
    let output = "used canary-key twice: canary-key";
    assert!(!shown(output, &["canary-key", ""], false).contains("canary"));
    assert_eq!(shown(output, &["canary-key"], true), output);
}
