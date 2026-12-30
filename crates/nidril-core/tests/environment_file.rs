use nidril_core::environment_file::{export, import};
use std::collections::BTreeMap;

#[test]
fn a_bad_line_imports_nothing_and_values_are_not_exported_by_default() {
    let mut variables = BTreeMap::new();
    assert_eq!(
        import(&mut variables, "# note\nTOKEN=canary\nPORT=80\n"),
        Ok(2)
    );
    let before = variables.clone();
    for (text, line) in [
        ("NEW=1\nnot a line", 2),
        ("NEW=1\n2BAD=x", 2),
        ("A=1\nA=2", 2),
        ("=x", 1),
    ] {
        assert_eq!(import(&mut variables, text), Err(line), "{text}");
        assert_eq!(variables, before);
    }
    assert!(!export(&variables, false).contains("canary"));
    assert!(export(&variables, true).contains("TOKEN=canary"));
}
