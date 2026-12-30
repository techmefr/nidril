use nidril_core::placement::{spread, Cause, Host, Needs};

fn host(name: &str, zone: &str) -> Host {
    Host {
        name: name.into(),
        zone: zone.into(),
        online: true,
        draining: false,
        free_memory: 8,
        gpus: 0,
        runtimes: vec!["oci".into()],
    }
}

fn needs(memory: u64, gpus: u32) -> Needs {
    Needs {
        memory,
        gpus,
        runtime: "oci".into(),
    }
}

#[test]
fn when_no_host_fits_the_plan_fails_and_says_why() {
    let mut off = host("off", "b");
    off.online = false;
    let hosts = [host("small", "a"), off];
    let refused = spread(&hosts, &needs(16, 1), 1).unwrap_err();
    assert_eq!(
        refused.causes,
        [
            ("small".to_string(), vec![Cause::Memory, Cause::Gpu]),
            (
                "off".to_string(),
                vec![Cause::Offline, Cause::Memory, Cause::Gpu]
            ),
        ]
    );
}

#[test]
fn a_draining_host_takes_nothing_new() {
    let mut draining = host("old", "a");
    draining.draining = true;
    let hosts = [draining, host("new", "b")];
    assert_eq!(spread(&hosts, &needs(1, 0), 1).unwrap(), ["new"]);
}

#[test]
fn replicas_go_to_different_zones_or_none_is_created() {
    let hosts = [host("one", "a"), host("two", "a"), host("three", "b")];
    assert_eq!(spread(&hosts, &needs(1, 0), 2).unwrap(), ["one", "three"]);
    assert!(spread(&hosts, &needs(1, 0), 3).is_err());
}
