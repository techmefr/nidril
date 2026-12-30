use nidril_core::{
    access::{Effect, Object, Rule, Scope, Verb},
    tools::{call, Refused, Token, Tool},
};

const CATALOGUE: [Tool; 2] = [
    Tool {
        name: "status",
        verb: Verb::Read,
    },
    Tool {
        name: "deploy",
        verb: Verb::Deploy,
    },
];

fn rule(verb: Verb) -> Rule {
    Rule {
        principal: "assistant".into(),
        effect: Effect::Allow,
        verb,
        scope: Scope {
            organisation: "home".into(),
            environment: Some("staging".into()),
            ..Scope::default()
        },
        not_before: None,
        expires_at: None,
    }
}

fn target(environment: &str) -> Object {
    Object {
        organisation: "home".into(),
        project: "site".into(),
        environment: environment.into(),
        host: "lab".into(),
        resource: "blog".into(),
    }
}

fn ask(name: &str, revoked: bool, environment: &str, approved: bool) -> Result<(), Refused> {
    let token = Token {
        principal: "assistant",
        revoked,
    };
    let rules = [rule(Verb::Read), rule(Verb::Deploy)];
    call(
        &CATALOGUE,
        name,
        &token,
        &rules,
        &target(environment),
        approved,
        0,
    )
}

#[test]
fn a_staging_token_reads_staging_and_nothing_of_production() {
    assert_eq!(ask("status", false, "staging", false), Ok(()));
    assert_eq!(
        ask("status", false, "production", false),
        Err(Refused::NotAllowed)
    );
    assert_eq!(
        ask("deploy", false, "production", true),
        Err(Refused::NotAllowed)
    );
}

#[test]
fn nothing_gets_past_approval_an_unknown_tool_or_a_revoked_token() {
    assert_eq!(
        ask("deploy", false, "staging", false),
        Err(Refused::NeedsApproval)
    );
    assert_eq!(
        ask("shell", false, "staging", true),
        Err(Refused::UnknownTool)
    );
    assert_eq!(ask("status", true, "staging", false), Err(Refused::Revoked));
}
