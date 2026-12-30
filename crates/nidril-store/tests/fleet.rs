use nidril_core::access::{Effect, Rule, Scope, Verb};
use nidril_store::{Place, Store, StoreError};

#[test]
fn enrolments_places_and_rules_survive_a_restart_and_bad_rules_close_the_door() {
    let path = std::env::temp_dir().join(format!("nidril-fleet-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let place = Place {
        organisation: "home".into(),
        project: "site".into(),
        environment: "production".into(),
    };
    let rule = Rule {
        principal: "ana".into(),
        effect: Effect::Deny,
        verb: Verb::Rollback,
        scope: Scope {
            organisation: "home".into(),
            host: Some("lab".into()),
            ..Scope::default()
        },
        not_before: None,
        expires_at: Some(42),
    };
    {
        let mut store = Store::open(&path).unwrap();
        store.enrol(&[1, 2], "lab").unwrap();
        store.enrol(&[3, 4], "lab").unwrap();
        store.enrol(&[5], "other").unwrap();
        store.place("lab", &place).unwrap();
        store.add_rule(&rule).unwrap();
        let endless = Rule {
            expires_at: Some(u64::MAX),
            ..rule.clone()
        };
        assert!(matches!(
            store.add_rule(&endless),
            Err(StoreError::UnreadableRule)
        ));
    }
    let mut store = Store::open(&path).unwrap();
    assert_eq!(store.enrolled(&[1, 2]).unwrap().as_deref(), Some("lab"));
    assert_eq!(store.place_of("lab").unwrap(), Some(place));
    assert_eq!(store.rules().unwrap(), vec![rule]);
    store.revoke("lab").unwrap();
    assert_eq!(store.enrolled(&[3, 4]).unwrap(), None);
    assert_eq!(store.enrolled(&[5]).unwrap().as_deref(), Some("other"));
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute("UPDATE rules SET verb = 'anything'", [])
        .unwrap();
    assert!(matches!(store.rules(), Err(StoreError::UnreadableRule)));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn an_enrolment_ends_on_its_date_and_a_rule_can_be_removed() {
    let path = std::env::temp_dir().join(format!("nidril-dated-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut store = Store::open(&path).unwrap();
    store.enrol_until(&[1], "lab", 100).unwrap();
    assert_eq!(store.enrolled_at(&[1], 99).unwrap().as_deref(), Some("lab"));
    assert_eq!(store.enrolled_at(&[1], 100).unwrap(), None);
    store.enrol(&[2], "lab").unwrap();
    assert!(store.enrolled_at(&[2], u32::MAX.into()).unwrap().is_some());
    let rule = Rule {
        principal: "ana".into(),
        effect: Effect::Allow,
        verb: Verb::Read,
        scope: Scope {
            organisation: "home".into(),
            ..Scope::default()
        },
        not_before: None,
        expires_at: None,
    };
    store.add_rule(&rule).unwrap();
    assert_eq!(store.remove_rule(&rule).unwrap(), 1);
    assert!(store.rules().unwrap().is_empty());
    std::fs::remove_file(&path).unwrap();
}
