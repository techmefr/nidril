use nidril_core::network::{expose, Network};

#[test]
fn a_bad_route_leaves_the_old_one_and_staging_needs_a_rule_to_reach_production() {
    let mut network = Network::default();
    assert!(network.route("blog.example.org", "blog:8080"));
    for bad in ["blog", "blog:99999", ":80"] {
        assert!(!network.route("blog.example.org", bad), "{bad}");
    }
    assert_eq!(network.upstream("blog.example.org"), Some("blog:8080"));
    let staging = ("staging", "web");
    let database = ("production", "db");
    assert!(!network.reaches(staging, database));
    assert!(network.reaches(("production", "web"), database));
    network.allow("staging/web", "production/db");
    assert!(network.reaches(staging, database));
}

#[test]
fn a_deployment_changes_no_record_and_a_refused_plan_leaves_the_zone() {
    let mut network = Network::default();
    let plan = [("blog.example.org".to_string(), "192.0.2.1".to_string())];
    assert!(network.change_records(&plan, true));
    let zone = network.records().clone();
    assert!(network.deployed("blog.example.org", "blog:8080"));
    let other = [("blog.example.org".to_string(), "192.0.2.9".to_string())];
    assert!(!network.change_records(&other, false));
    assert_eq!(network.records(), &zone);
}

#[test]
fn without_public_ports_it_stays_private_and_a_certificate_failure_shows() {
    let private = expose(false, false);
    assert!(!private.public && !private.certificate_problem);
    let failed = expose(true, false);
    assert!(failed.certificate_problem && !failed.public);
    assert!(failed.tls_required && failed.firewall_on);
    assert!(expose(true, true).public);
}
