use nidril_core::{
    access::{Effect, Object, Rule, Scope, Verb},
    project::{search, Environment, Project, Refused, SecretRef, Service, Stage},
};

fn allow(principal: &str, verb: Verb, project: Option<&str>) -> Rule {
    Rule {
        principal: principal.into(),
        effect: Effect::Allow,
        verb,
        scope: Scope {
            organisation: "home".into(),
            project: project.map(Into::into),
            ..Scope::default()
        },
        not_before: None,
        expires_at: None,
    }
}

fn project(id: u64, name: &str) -> Project {
    Project {
        id,
        organisation: "home".into(),
        name: name.into(),
        jobs: vec![id * 10],
        secret_refs: vec![id * 100],
    }
}

fn service(id: u64, of: Stage) -> Service {
    Service {
        id,
        name: "cms".into(),
        secrets: vec![SecretRef {
            name: "token".into(),
            of,
        }],
        volumes: vec!["uploads".into()],
    }
}

#[test]
fn renaming_keeps_jobs_and_secrets_and_search_respects_rights() {
    let mut projects = vec![project(1, "blog"), project(2, "blog-private")];
    let rules = [allow("ana", Verb::Read, Some("1"))];
    let found = |projects: &[Project], text: &str| -> Vec<u64> {
        search(projects, text, &rules, "ana", 0)
            .iter()
            .map(|p| p.id)
            .collect()
    };
    assert_eq!(found(&projects, "blog"), [1]);
    projects[0].rename("journal");
    assert_eq!(found(&projects, "journal"), [1]);
    assert_eq!(projects[0].jobs, [10]);
    assert_eq!(projects[0].secret_refs, [100]);
}

#[test]
fn a_preview_cloned_from_staging_has_new_ids_and_nothing_of_production() {
    let mut staging = Environment {
        id: 1,
        stage: Stage::Staging,
        services: vec![service(2, Stage::Staging), service(3, Stage::Production)],
        quota: 5,
    };
    let mut next = 10;
    let preview = staging.clone_as(Stage::Preview, &mut next);
    let mut ids: Vec<u64> = preview.services.iter().map(|s| s.id).collect();
    ids.push(preview.id);
    assert!(ids.iter().all(|id| *id > 10));
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 3);
    assert_eq!(preview.services[0].secrets.len(), 1);
    assert!(preview.services[1].secrets.is_empty());
    assert!(preview.services.iter().all(|s| s.volumes.is_empty()));
    staging.services.clear();
    assert_eq!(preview.services.len(), 2);
}

#[test]
fn over_quota_creates_nothing_and_production_needs_the_role() {
    let object = Object {
        organisation: "home".into(),
        project: "1".into(),
        environment: "production".into(),
        host: String::new(),
        resource: String::new(),
    };
    let mut production = Environment {
        id: 1,
        stage: Stage::Production,
        services: Vec::new(),
        quota: 1,
    };
    let rules = [allow("lead", Verb::Approve, None)];
    let mut add = |who: &str, id| {
        production.add(service(id, Stage::Production), &rules, who, &object, 0)
    };
    assert_eq!(add("dev", 2), Err(Refused::ProductionNeedsApprover));
    assert_eq!(add("lead", 3), Ok(()));
    assert_eq!(add("lead", 4), Err(Refused::Quota));
    assert_eq!(production.services.len(), 1);
}
