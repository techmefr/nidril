use nidril_core::alerts::{Alerts, Notice};

#[test]
fn a_lasting_problem_does_not_spam_and_recovery_and_lost_messages_show() {
    let mut alerts = Alerts::reminding_every(3600);
    assert_eq!(
        alerts.observe("disk", false, 0),
        Some(Notice::Firing("disk".into()))
    );
    for minute in 1..60 {
        assert_eq!(alerts.observe("disk", false, minute * 60), None);
    }
    assert_eq!(
        alerts.observe("disk", false, 3600),
        Some(Notice::Reminder("disk".into()))
    );
    alerts.delivered("mail", false);
    assert_eq!(alerts.broken_destinations(), ["mail"]);
    assert_eq!(
        alerts.observe("disk", true, 3700),
        Some(Notice::Recovered("disk".into()))
    );
    assert_eq!(alerts.observe("disk", true, 3800), None);
    alerts.delivered("mail", true);
    assert!(alerts.broken_destinations().is_empty());
}
