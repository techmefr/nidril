use nidril_core::extension::{admit, Manifest, Refused};

fn manifest(name: &str, api: u32, permissions: &[&str]) -> Manifest {
    Manifest {
        name: name.into(),
        api,
        permissions: permissions.iter().map(|p| p.to_string()).collect(),
    }
}

#[test]
fn an_unknown_incompatible_or_greedy_extension_gets_nothing() {
    let known = ["backup"];
    let grantable = ["read-jobs"];
    let check = |m: &Manifest| admit(m, &known, 1, &grantable);
    assert_eq!(check(&manifest("backup", 1, &["read-jobs"])), Ok(()));
    assert_eq!(check(&manifest("other", 1, &[])), Err(Refused::Unknown));
    assert_eq!(
        check(&manifest("backup", 2, &[])),
        Err(Refused::Incompatible(2))
    );
    assert_eq!(
        check(&manifest("backup", 1, &["read-jobs", "root"])),
        Err(Refused::TooMuch(vec!["root".into()]))
    );
}
