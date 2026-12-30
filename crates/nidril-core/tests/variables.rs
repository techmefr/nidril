use nidril_core::variables::{resolve, Phase, Scope, Target, Value, Variable};

fn target(environment: &str) -> Target {
    Target {
        project: "gcompi".into(),
        environment: environment.into(),
        service: "cms".into(),
    }
}

fn environment(name: &str) -> Scope {
    Scope::Environment {
        project: "gcompi".into(),
        environment: name.into(),
    }
}

fn service(environment: &str) -> Scope {
    Scope::Service {
        project: "gcompi".into(),
        environment: environment.into(),
        service: "cms".into(),
    }
}

fn variable(name: &str, scope: Scope, value: &str) -> Variable {
    Variable {
        name: name.into(),
        phase: Phase::Runtime,
        scope,
        value: Value::Plain(value.into()),
    }
}

#[test]
fn the_most_specific_definition_wins_and_names_its_scope() {
    let variables = [
        variable("URL", service("prod"), "service"),
        variable("URL", Scope::Global, "global"),
        variable("URL", environment("prod"), "environment"),
        variable("URL", Scope::Project("gcompi".into()), "project"),
    ];
    let resolved = resolve(&variables, &target("prod"), Phase::Runtime).unwrap();
    assert_eq!(resolved["URL"].value, Value::Plain("service".into()));
    assert_eq!(resolved["URL"].from, service("prod"));
}

#[test]
fn a_production_secret_is_not_resolved_from_preview() {
    let mut secret = variable("TOKEN", environment("prod"), "");
    secret.value = Value::SecretRef("vault/prod/token".into());
    let resolved = resolve(&[secret], &target("preview"), Phase::Runtime).unwrap();
    assert!(resolved.is_empty());
}

#[test]
fn another_project_never_applies() {
    let other = variable("URL", Scope::Project("other".into()), "x");
    let resolved = resolve(&[other], &target("prod"), Phase::Runtime).unwrap();
    assert!(resolved.is_empty());
}

#[test]
fn build_and_runtime_values_stay_apart() {
    let runtime = variable("KEY", Scope::Global, "runtime");
    let build = resolve(&[runtime], &target("prod"), Phase::Build).unwrap();
    assert!(build.is_empty());
}

#[test]
fn two_definitions_at_one_level_are_refused_unless_overridden() {
    let mut variables = vec![
        variable("URL", Scope::Global, "one"),
        variable("URL", Scope::Global, "two"),
    ];
    let refusal = resolve(&variables, &target("prod"), Phase::Runtime).unwrap_err();
    assert_eq!(refusal.name, "URL");
    variables.push(variable("URL", service("prod"), "service"));
    assert!(resolve(&variables, &target("prod"), Phase::Runtime).is_ok());
}
