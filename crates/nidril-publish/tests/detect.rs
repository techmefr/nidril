use nidril_publish::detect::command;

#[test]
fn a_single_lock_file_gives_the_command_and_anything_else_is_asked() {
    for (lock, tool) in [
        ("package-lock.json", "npm ci"),
        ("pnpm-lock.yaml", "pnpm install"),
        ("yarn.lock", "yarn install"),
    ] {
        let found = command(&["package.json", lock]).unwrap();
        assert_eq!(found[..2], ["sh", "-c"]);
        assert!(found[2].starts_with(tool), "{lock}");
    }
    assert!(command(&["index.html"]).is_err());
    assert!(command(&["package.json"])
        .unwrap_err()
        .contains("lock file"));
    let both = command(&["package.json", "yarn.lock", "package-lock.json"]).unwrap_err();
    assert!(both.contains("package-lock.json") && both.contains("yarn.lock"));
}
