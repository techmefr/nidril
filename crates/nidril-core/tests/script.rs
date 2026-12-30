use nidril_core::{
    access::{Effect, Object, Rule, Scope, Verb},
    script::{admit, Parameter, Refused, Script},
};
use std::collections::BTreeMap;

#[test]
fn an_unapproved_script_a_bad_argument_or_another_scope_starts_nothing() {
    let script = |name: &str, approved| Script {
        name: name.into(),
        version: 3,
        approved,
        parameters: [
            ("days".to_string(), Parameter::Number { min: 1, max: 30 }),
            (
                "level".to_string(),
                Parameter::Choice(vec!["info".into(), "error".into()]),
            ),
        ]
        .into(),
    };
    let catalogue = [script("prune", true), script("draft", false)];
    let rules = [Rule {
        principal: "ana".into(),
        effect: Effect::Allow,
        verb: Verb::Deploy,
        scope: Scope {
            organisation: "home".into(),
            environment: Some("staging".into()),
            ..Scope::default()
        },
        not_before: None,
        expires_at: None,
    }];
    let target = |environment: &str| Object {
        organisation: "home".into(),
        project: "site".into(),
        environment: environment.into(),
        host: "lab".into(),
        resource: "logs".into(),
    };
    let arguments = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    let good = arguments(&[("days", "7"), ("level", "error")]);
    let start = |name: &str, args: &BTreeMap<String, String>, environment: &str| {
        admit(
            &catalogue,
            name,
            args,
            &rules,
            "ana",
            &target(environment),
            0,
        )
    };
    assert_eq!(start("prune", &good, "staging").unwrap().version, 3);
    assert_eq!(
        start("prune", &good, "production"),
        Err(Refused::OutOfScope)
    );
    assert_eq!(start("draft", &good, "staging"), Err(Refused::NotApproved));
    assert_eq!(start("rm", &good, "staging"), Err(Refused::Unknown));
    for bad in [
        arguments(&[("days", "0"), ("level", "error")]),
        arguments(&[("days", "7; reboot"), ("level", "error")]),
        arguments(&[("days", "7"), ("level", "$(id)")]),
        arguments(&[("days", "7")]),
        arguments(&[("days", "7"), ("level", "error"), ("shell", "sh")]),
    ] {
        assert!(matches!(
            start("prune", &bad, "staging"),
            Err(Refused::Argument(_))
        ));
    }
}
