use nidril_core::volumes::Host;

#[test]
fn a_new_image_keeps_the_volume_and_removing_the_service_keeps_the_data() {
    let mut host = Host::default();
    host.run("db", "postgres:16", "db-data");
    assert!(host.replace_image("db", "postgres:17"));
    assert_eq!(host.volume_of("db"), Some("db-data"));
    assert!(!host.delete_volume("db-data", "db-data"));
    host.remove_service("db");
    assert!(host.has_volume("db-data"));
    assert!(!host.delete_volume("db-data", "db"));
    assert!(host.delete_volume("db-data", "db-data"));
}
