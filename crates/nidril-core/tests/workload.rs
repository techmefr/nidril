use nidril_core::workload::{check, Kind, Refused, Runtime, Workload};

const ALL: [Runtime; 4] = [
    Runtime::Static,
    Runtime::Systemd,
    Runtime::Oci,
    Runtime::Compose,
];

fn workload(kind: Kind, runtime: Runtime) -> Workload {
    Workload {
        kind,
        runtime,
        domain: None,
        privileged: false,
        host_network: false,
        host_paths: Vec::new(),
    }
}

#[test]
fn an_unsupported_runtime_is_named_and_refused_without_fallback() {
    for runtime in ALL {
        let site = workload(Kind::Web, runtime);
        assert_eq!(check(&site, &ALL), Ok(()));
        let others: Vec<Runtime> = ALL.into_iter().filter(|r| *r != runtime).collect();
        assert_eq!(
            check(&site, &others),
            Err(vec![Refused::Unsupported(runtime)])
        );
    }
}

#[test]
fn a_worker_gets_no_domain_and_dangerous_compose_is_blocked() {
    for kind in [Kind::Private, Kind::Worker, Kind::Cron, Kind::NoIngress] {
        let mut hidden = workload(kind, Runtime::Oci);
        hidden.domain = Some("example.org".into());
        assert_eq!(
            check(&hidden, &ALL),
            Err(vec![Refused::DomainNotAllowed(kind)])
        );
    }
    let mut stack = workload(Kind::Web, Runtime::Compose);
    stack.privileged = true;
    stack.host_network = true;
    stack.host_paths = vec!["/var/run/docker.sock".into()];
    assert_eq!(
        check(&stack, &ALL),
        Err(vec![
            Refused::Privileged,
            Refused::HostNetwork,
            Refused::HostPath("/var/run/docker.sock".into()),
        ])
    );
}
