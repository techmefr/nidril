use nidril_core::routes::{expired, Refused, Routes};

#[test]
fn a_port_is_taken_once_and_a_private_service_is_not_published_by_default() {
    let mut routes = Routes::default();
    assert_eq!(routes.reserve("lab", 443, "blog"), Ok(()));
    assert_eq!(routes.reserve("lab", 443, "blog"), Ok(()));
    assert_eq!(
        routes.reserve("lab", 443, "shop"),
        Err(Refused::PortTaken(443))
    );
    assert_eq!(routes.reserve("other", 443, "shop"), Ok(()));
    assert!(!routes.is_public("database"));
    assert_eq!(
        routes.publish("database", true, false),
        Err(Refused::PrivateService)
    );
    assert!(!routes.is_public("database"));
    let certificates = [("old".to_string(), 100), ("new".to_string(), 300)];
    assert_eq!(expired(&certificates, 100), ["old"]);
}
