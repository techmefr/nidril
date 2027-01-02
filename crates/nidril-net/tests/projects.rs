use nidril_core::{
    access::{Effect, Rule, Scope, Verb},
    job::{JobState, Observation},
};
use nidril_net::{Agent, Controller, Operator, Place};
use nidril_pki::{agent_tls, controller_tls, Authority, Keys, Role, Validity};
use nidril_store::Store;
use rustls::pki_types::CertificateDer;
use serde_json::{json, Value};
use std::{
    fs,
    net::{SocketAddr, TcpListener},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Barrier,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use time::OffsetDateTime;

static ID: AtomicU64 = AtomicU64::new(0);
const NAME: &str = "controller.internal";
const SOURCE: &str = "https://forge.example/me/app main";

fn validity() -> Validity {
    Validity {
        from: OffsetDateTime::now_utc() - time::Duration::hours(1),
        lifetime: time::Duration::hours(48),
    }
}

fn rule(principal: &str, verb: Verb, scope: Scope) -> Rule {
    Rule {
        principal: principal.into(),
        effect: Effect::Allow,
        verb,
        scope: Scope {
            organisation: "home".into(),
            ..scope
        },
        not_before: None,
        expires_at: None,
    }
}

/// `web-1` and `web-2` are in production and in test of the project `site`, and
/// `nas` in another one. `ana` administers them all.
struct Lab {
    dir: PathBuf,
    authority: Authority,
    controller: Arc<Controller>,
    address: SocketAddr,
    agents: Vec<(String, Agent)>,
}

impl Lab {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "nidril-projects-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let authority = Authority::generate(validity()).unwrap();
        let keys = Keys::generate().unwrap();
        let request = keys.signing_request().unwrap();
        let certificate = authority
            .issue(&request, NAME, Role::Controller, validity())
            .unwrap();
        let tls = controller_tls(authority.certificate(), certificate, &keys).unwrap();
        let store = Store::open(&dir.join("state.db")).unwrap();
        let controller = Arc::new(Controller::new(store));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let served = controller.clone();
        thread::spawn(move || served.serve(listener, Arc::new(tls), Duration::from_millis(100)));
        let mut lab = Self {
            dir,
            authority,
            controller,
            address,
            agents: Vec::new(),
        };
        for (name, project, environment) in [
            ("web-1", "site", "production"),
            ("web-2", "site", "test"),
            ("nas", "attic", "production"),
        ] {
            let (keys, certificate) = lab.identity(name);
            let tls = agent_tls(lab.authority.certificate(), certificate.clone(), &keys).unwrap();
            lab.controller.enrol(&certificate, name).unwrap();
            let place = Place {
                organisation: "home".into(),
                project: project.into(),
                environment: environment.into(),
            };
            lab.controller.place(name, place).unwrap();
            let agent = Agent::new(lab.address, NAME, tls).unwrap();
            lab.agents.push((name.into(), agent));
        }
        for verb in [Verb::Read, Verb::Deploy, Verb::Grant, Verb::Approve] {
            lab.allow("ana", verb, Scope::default());
        }
        lab
    }

    fn identity(&self, name: &str) -> (Keys, CertificateDer<'static>) {
        let keys = Keys::generate().unwrap();
        let request = keys.signing_request().unwrap();
        let certificate = self
            .authority
            .issue(&request, name, Role::Operator, validity())
            .unwrap();
        (keys, certificate)
    }

    fn operator(&self, name: &str) -> Operator {
        let (keys, certificate) = self.identity(name);
        let tls = agent_tls(self.authority.certificate(), certificate.clone(), &keys).unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        self.controller
            .add_operator(&certificate, name, now.as_secs() + 3600, None)
            .unwrap();
        Operator::new(self.address, NAME, tls).unwrap()
    }

    fn allow(&self, principal: &str, verb: Verb, scope: Scope) {
        self.controller
            .add_rule(&rule(principal, verb, scope))
            .unwrap();
    }

    fn store(&self) -> Store {
        Store::open(&self.dir.join("state.db")).unwrap()
    }

    fn answer(&self, host: &str, id: i64, is_done: bool, output: &str) {
        self.store().advance(id, JobState::Running).unwrap();
        let (_, agent) = self.agents.iter().find(|(name, _)| name == host).unwrap();
        agent.report(id, is_done, output).unwrap();
    }

    fn declare(&self, host: &str, output: &str) {
        let key = format!("declared {}", ID.fetch_add(1, Ordering::Relaxed));
        let id = self
            .controller
            .submit_action(host, &key, "declared")
            .unwrap();
        self.answer(host, id, true, output);
    }

    fn refusals(&self) -> usize {
        let all = self.controller.decisions().unwrap();
        all.iter()
            .filter(|one| one.verb == "create" && !one.allowed)
            .count()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn call(operator: &Operator, name: &str, body: Value) -> (u16, Value) {
    let (status, reply) = operator.call(name, &body.to_string()).unwrap();
    (status, serde_json::from_str(&reply).unwrap_or(Value::Null))
}

fn ask(operator: &Operator, agent: &str, key: &str, action: &str) -> (u16, Value) {
    let body = json!({ "agent": agent, "key": key, "action": action });
    call(operator, "submit", body)
}

fn create(operator: &Operator, agent: &str, name: &str) -> (u16, Value) {
    let action = format!("create node {name} {SOURCE}");
    ask(operator, agent, &format!("{agent} {name}"), &action)
}

fn quota(operator: &Operator, environment: Option<&str>, most: Value) -> u16 {
    let mut body = json!({ "organisation": "home", "project": "site", "applications": most });
    if let Some(environment) = environment {
        body["environment"] = environment.into();
    }
    call(operator, "quota", body).0
}

fn found(operator: &Operator, page: Value) -> Vec<String> {
    let (status, list) = call(operator, "projects", page);
    assert_eq!(status, 200, "{list}");
    let text = |one: &Value, key: &str| one[key].as_str().unwrap_or("-").to_string();
    list.as_array()
        .unwrap()
        .iter()
        .map(|one| match one["kind"].as_str() {
            Some("project") => text(one, "project"),
            Some("environment") => format!("{}/{}", text(one, "project"), text(one, "environment")),
            _ => format!("{}:{}", text(one, "agent"), text(one, "service")),
        })
        .collect()
}

fn site(operator: &Operator) -> Value {
    let page = json!({ "kind": "project", "project": "site" });
    call(operator, "projects", page).1[0].clone()
}

#[test]
fn a_new_name_breaks_no_job_no_secret_and_no_rule() {
    let lab = Lab::new();
    let ana = lab.operator("ana");
    let sealed = "a".repeat(120);
    let (_, kept) = ask(&ana, "web-1", "secret", &format!("set shop TOKEN {sealed}"));
    lab.controller.protect("home", "production", true).unwrap();
    let (_, waiting) = create(&ana, "web-1", "shop");
    let before = call(&ana, "job", waiting.clone()).1;

    let body = json!({ "organisation": "home", "project": "site", "name": " Boutique d’été ", "tags": ["public", "client", "public"] });
    assert_eq!(call(&ana, "rename", body), (200, json!({})));
    let body = json!({ "organisation": "home", "project": "site", "environment": "production", "name": "En ligne" });
    assert_eq!(call(&ana, "rename", body).0, 200);
    let body = json!({ "agent": "web-1", "service": "shop", "name": "Vitrine" });
    assert_eq!(call(&ana, "rename", body).0, 200);

    let told = site(&ana);
    assert_eq!(told["project"], "site");
    assert_eq!(told["name"], "Boutique d’été");
    assert_eq!(told["tags"], json!(["client", "public"]));
    // The plan to approve is the same one, and the rules still reach it.
    assert_eq!(call(&ana, "job", waiting).1, before);
    let (_, secret) = call(&ana, "job", kept);
    assert_eq!(secret["state"], "queued");
    assert_eq!(secret["agent"], "web-1");
    assert_eq!(ask(&ana, "web-1", "after", "unset shop TOKEN").0, 200);

    let back = json!({ "organisation": "home", "project": "site", "name": "" });
    assert_eq!(call(&ana, "rename", back).0, 200);
    let told = site(&ana);
    assert_eq!(told["name"], Value::Null);
    assert_eq!(told["tags"], json!(["client", "public"]));
}

#[test]
fn only_who_administers_a_place_names_or_limits_it() {
    let lab = Lab::new();
    lab.declare("web-1", "shop node");
    let (bob, eve) = (lab.operator("bob"), lab.operator("eve"));
    let whole = || Scope {
        project: Some("site".into()),
        ..Scope::default()
    };
    lab.allow("bob", Verb::Read, whole());
    lab.allow("bob", Verb::Deploy, whole());
    let production = Scope {
        environment: Some("production".into()),
        ..whole()
    };
    lab.allow("eve", Verb::Grant, production);
    let project = json!({ "organisation": "home", "project": "site", "name": "Mine" });
    let part = json!({ "organisation": "home", "project": "site", "environment": "production", "name": "Mine" });
    let service = json!({ "agent": "web-1", "service": "shop", "name": "Mine" });
    for body in [&project, &part, &service] {
        assert_eq!(call(&bob, "rename", body.clone()).0, 403);
    }
    assert_eq!(quota(&bob, None, json!(9)), 403);

    assert_eq!(call(&eve, "rename", project.clone()).0, 403);
    assert_eq!(quota(&eve, None, json!(9)), 403);
    assert_eq!(call(&eve, "rename", part.clone()).0, 200);
    assert_eq!(quota(&eve, Some("production"), json!(9)), 200);
    assert_eq!(call(&eve, "rename", service).0, 200);

    // A denial on one host of the project is enough.
    let ana = lab.operator("ana");
    let denied = Rule {
        effect: Effect::Deny,
        ..rule(
            "ana",
            Verb::Grant,
            Scope {
                host: Some("web-2".into()),
                ..Scope::default()
            },
        )
    };
    lab.controller.add_rule(&denied).unwrap();
    assert_eq!(call(&ana, "rename", project).0, 403);
    assert_eq!(call(&ana, "rename", part).0, 200);
    let all = lab.controller.decisions().unwrap();
    let refused = |verb: &str| all.iter().filter(|d| d.verb == verb && !d.allowed).count();
    assert_eq!((refused("rename"), refused("quota")), (4, 2));
}

#[test]
fn a_search_finds_names_identifiers_and_tags_one_may_read_and_nothing_else() {
    let lab = Lab::new();
    lab.declare(
        "web-1",
        "shop node\nblog site\nledger database\nlabels=shop front",
    );
    lab.declare("nas", "photos image");
    let ana = lab.operator("ana");
    for body in [
        json!({ "organisation": "home", "project": "attic", "name": "Boutique secrète", "tags": ["client"] }),
        json!({ "organisation": "home", "project": "site", "name": "Boutique", "tags": ["client"] }),
        json!({ "agent": "web-1", "service": "blog", "name": "Carnet", "tags": ["client"] }),
    ] {
        assert_eq!(call(&ana, "rename", body).0, 200);
    }
    let by_name = json!({ "search": "BOUTIQUE" });
    assert_eq!(found(&ana, by_name.clone()), ["attic", "site"]);
    assert_eq!(found(&ana, json!({ "search": "sho" })), ["web-1:shop"]);
    let services = json!({ "tag": "client", "kind": "service" });
    assert_eq!(found(&ana, services), ["web-1:blog"]);
    assert_eq!(
        found(&ana, json!({ "project": "site", "environment": "test" })),
        ["site/test"]
    );
    assert_eq!(found(&ana, json!({})).len(), 8);

    let (bob, eve) = (lab.operator("bob"), lab.operator("eve"));
    let blog = Scope {
        resource: Some("blog".into()),
        ..Scope::default()
    };
    lab.allow("bob", Verb::Read, blog);
    assert_eq!(found(&bob, by_name.clone()), ["site"]);
    assert_eq!(
        found(&bob, json!({})),
        ["site", "site/production", "web-1:blog"]
    );
    assert_eq!(site(&bob)["used"], Value::Null);
    assert_eq!(site(&ana)["used"], 2);
    assert!(found(&eve, by_name).is_empty());
    assert!(found(&eve, json!({})).is_empty());
}

#[test]
fn beyond_the_quota_nothing_is_created_and_it_is_said() {
    let lab = Lab::new();
    lab.declare("web-1", "shop node\nledger database");
    let ana = lab.operator("ana");
    assert_eq!(quota(&ana, None, json!(3)), 200);
    assert_eq!(quota(&ana, Some("test"), json!(1)), 200);

    let (status, blog) = create(&ana, "web-2", "blog");
    assert_eq!(status, 200);
    let jobs = call(&ana, "jobs", json!({})).1.as_array().unwrap().len();
    let (status, told) = create(&ana, "web-2", "wiki");
    assert_eq!(status, 409);
    assert_eq!(
        told["error"],
        "over the quota of home/site/test, limited to 1"
    );
    assert_eq!(create(&ana, "web-1", "wiki").0, 200);
    for action in [
        "create image notes docker.io/me/notes:1 80".to_string(),
        "adopt docker old notes".to_string(),
        format!("together notes + create node notes {SOURCE}"),
    ] {
        let (status, told) = ask(&ana, "web-1", &action, &action);
        assert_eq!(status, 409, "{action}");
        assert_eq!(told["error"], "over the quota of home/site, limited to 3");
    }
    assert!(lab
        .controller
        .submit_action("web-1", "here", &format!("create node notes {SOURCE}"))
        .is_err());
    assert_eq!(
        call(&ana, "jobs", json!({})).1.as_array().unwrap().len(),
        jobs + 1
    );
    assert_eq!(lab.refusals(), 5);

    // The same request, what is not an application, and another project go on.
    assert_eq!(create(&ana, "web-2", "blog"), (200, blog.clone()));
    assert_eq!(ask(&ana, "web-1", "db", "create database notes").0, 200);
    assert_eq!(create(&ana, "nas", "photos").0, 200);

    // A creation that fails, or an application removed, makes room again.
    lab.answer("web-2", blog["id"].as_i64().unwrap(), false, "no");
    assert_eq!(create(&ana, "web-2", "wiki").0, 200);
    assert_eq!(create(&ana, "web-1", "notes").0, 409);
    let (_, gone) = ask(&ana, "web-1", "gone", "remove shop");
    assert_eq!(create(&ana, "web-1", "notes").0, 409);
    lab.answer("web-1", gone["id"].as_i64().unwrap(), true, "recorded");
    assert_eq!(create(&ana, "web-1", "notes").0, 200);

    assert_eq!(quota(&ana, None, Value::Null), 200);
    assert_eq!(create(&ana, "web-1", "more").0, 200);
}

#[test]
fn of_two_requests_for_the_last_room_one_is_refused() {
    let lab = Lab::new();
    let ana = lab.operator("ana");
    assert_eq!(quota(&ana, None, json!(1)), 200);
    for round in 0..8 {
        let start = Arc::new(Barrier::new(2));
        // A second controller on the same file, as the command line is.
        let asked = [("web-1", lab.controller.clone()), {
            ("web-2", Arc::new(Controller::new(lab.store())))
        }]
        .map(|(host, controller)| {
            let start = start.clone();
            thread::spawn(move || {
                let action = format!("create node app-{host} {SOURCE}");
                start.wait();
                controller.submit_action(host, &format!("{round} {host}"), &action)
            })
        });
        let done: Vec<i64> = asked
            .into_iter()
            .filter_map(|one| one.join().unwrap().ok())
            .collect();
        assert_eq!(done.len(), 1, "round {round}");
        lab.controller.cancel(done[0]).unwrap();
    }
    assert_eq!(lab.refusals(), 8);
}

#[test]
fn a_quota_lowered_meanwhile_stops_the_latest_requests_at_their_turn() {
    let lab = Lab::new();
    let ana = lab.operator("ana");
    let (_, first) = create(&ana, "web-1", "one");
    let (_, second) = create(&ana, "web-1", "two");
    assert_eq!(quota(&ana, None, json!(1)), 200);
    lab.answer("web-1", first["id"].as_i64().unwrap(), true, "recorded");
    let (_, agent) = &lab.agents[0];
    agent.run_once().unwrap();
    let (_, job) = call(&ana, "job", second);
    assert_eq!(job["state"], "failed");
    assert_eq!(job["output"], "over the quota of home/site, limited to 1");
    assert_eq!(lab.refusals(), 1);
}

#[test]
fn a_removal_seen_by_somebody_makes_room_and_a_revoked_host_has_nothing() {
    let lab = Lab::new();
    let ana = lab.operator("ana");
    lab.declare("web-1", "shop node");
    lab.declare("web-2", "blog node");
    assert_eq!(site(&ana)["used"], 2);
    let id = lab
        .controller
        .submit_action("web-1", "gone", "remove shop")
        .unwrap();
    for state in [JobState::Running, JobState::Unknown] {
        lab.store().advance(id, state).unwrap();
    }
    lab.controller.reconcile(id, Observation::Applied).unwrap();
    assert_eq!(site(&ana)["used"], 1);
    lab.controller.revoke("web-2").unwrap();
    assert_eq!(site(&ana)["used"], 0);
    assert_eq!(
        found(&ana, json!({ "project": "site" })),
        ["site", "site/production"]
    );
}

#[test]
fn what_is_not_a_name_a_tag_or_a_quota_is_refused() {
    let lab = Lab::new();
    lab.declare("web-1", "shop node");
    let ana = lab.operator("ana");
    let many: Vec<String> = (0..13).map(|n| format!("t{n}")).collect();
    for more in [
        json!({}),
        json!({ "name": "a\nb" }),
        json!({ "name": "a".repeat(81) }),
        json!({ "name": "a", "tags": ["Not a tag"] }),
        json!({ "name": "a", "tags": many }),
        json!({ "name": "a", "agent": "web-1" }),
        json!({ "name": "a", "environment": "" }),
    ] {
        let mut body = json!({ "organisation": "home", "project": "site" });
        body.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        assert_eq!(call(&ana, "rename", body).0, 400, "{more}");
    }
    assert_eq!(quota(&ana, None, json!(-1)), 400);
    assert_eq!(quota(&ana, None, json!(10_001)), 400);
    let silent = json!({ "organisation": "home", "project": "site" });
    assert_eq!(call(&ana, "quota", silent).0, 400);
    assert_eq!(call(&ana, "projects", json!({ "kind": "host" })).0, 400);
    let nowhere = json!({ "organisation": "home", "project": "gone", "name": "a" });
    assert_eq!(call(&ana, "rename", nowhere).0, 404);
    let absent = json!({ "agent": "web-1", "service": "gone", "name": "a" });
    assert_eq!(call(&ana, "rename", absent).0, 404);
}
