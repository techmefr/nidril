//! What a script sees: exit codes, JSON, and the shape of the API answers.

use serde_json::{json, Value};
use std::{
    fs,
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command, Output},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};

static ID: AtomicU64 = AtomicU64::new(0);

struct Lab {
    dir: PathBuf,
    address: String,
    server: Child,
}

impl Lab {
    /// A served controller with one placed agent and the operator `ana`.
    fn new() -> Self {
        let id = ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("nidril-cli-{}-{id}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for name in ["state", "ana", "out"] {
            fs::create_dir(dir.join(name)).unwrap();
        }
        // An address of its own: nobody takes the port before the server does.
        let free = TcpListener::bind(format!("127.0.{}.1:0", id + 1)).unwrap();
        let address = free.local_addr().unwrap().to_string();
        drop(free);
        let fleet = |args: &[&str]| {
            let output = Command::new(env!("CARGO_BIN_EXE_nidril-fleet"))
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(output.status.success(), "{args:?}");
        };
        fleet(&["controller-init", "state"]);
        fleet(&["operator-keys", "ana"]);
        fleet(&[
            "operator-add",
            "state",
            "ana/operator.csr",
            "ana",
            "out/operator.crt",
            "1",
        ]);
        fs::copy(dir.join("out/operator.crt"), dir.join("ana/operator.crt")).unwrap();
        fs::copy(dir.join("out/ca.crt"), dir.join("ana/ca.crt")).unwrap();
        fleet(&["place", "state", "web", "home", "site", "production"]);
        let server = Command::new(env!("CARGO_BIN_EXE_nidril-fleet"))
            .args(["controller-serve", "state", &address])
            .current_dir(&dir)
            .spawn()
            .unwrap();
        for _ in 0..100 {
            if TcpStream::connect(&address).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        Self {
            dir,
            address,
            server,
        }
    }

    fn fleet(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_nidril-fleet"))
            .args(args)
            .current_dir(&self.dir)
            .output()
            .unwrap()
    }

    fn rule(&self, effect: &str, verb: &str) {
        let done = self.fleet(&["rule", "state", "ana", effect, verb, "home"]);
        assert!(done.status.success());
    }

    fn api(&self, call: &str, body: &Value) -> (i32, Value) {
        let body = body.to_string();
        let output = self.fleet(&["api", "ana", &self.address, call, &body]);
        let json =
            serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{call}: not JSON"));
        (output.status.code().unwrap(), json)
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Field names and JSON types, so that a removed or retyped field is seen.
fn shape(value: &Value) -> Value {
    match value {
        Value::Null => json!("null"),
        Value::Bool(_) => json!("bool"),
        Value::Number(_) => json!("number"),
        Value::String(_) => json!("string"),
        Value::Array(items) => Value::Array(items.iter().take(1).map(shape).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(name, value)| (name.clone(), shape(value)))
                .collect(),
        ),
    }
}

/// Version 1 of the API. Adding a field is allowed; losing or retyping one of
/// these breaks existing clients and must raise the version.
fn keeps(expected: &Value, got: &Value) -> bool {
    match (expected, got) {
        (Value::Object(expected), Value::Object(got)) => expected
            .iter()
            .all(|(name, inner)| got.get(name).is_some_and(|g| keeps(inner, g))),
        (Value::Array(expected), Value::Array(got)) => {
            expected.iter().zip(got).all(|(e, g)| keeps(e, g))
        }
        (expected, got) => expected == got,
    }
}

#[test]
fn a_script_tells_success_refusal_and_absence_apart() {
    let lab = Lab::new();
    let submit = json!({"agent": "web", "key": "k", "action": "status blog"});
    let (code, reply) = lab.api("submit", &submit);
    assert_eq!((code, &reply["status"]), (2, &json!(403)), "{reply}");
    assert_eq!(reply["error"], "refused");
    let (code, reply) = lab.api("job", &json!({"id": 999}));
    assert_eq!((code, &reply["error"]), (3, &json!("not_found")));
    let (code, reply) = lab.api("submit", &json!({"nonsense": true}));
    assert_eq!((code, &reply["error"]), (5, &json!("bad_request")));
    let (code, _) = lab.api("me", &json!({}));
    assert_eq!(code, 0);
}

#[test]
fn an_absent_or_mute_controller_is_not_mistaken_for_a_refusal() {
    let lab = Lab::new();
    let closed = lab.fleet(&["api", "ana", "127.0.0.1:1", "me"]);
    assert_eq!(closed.status.code(), Some(6));
    let reply: Value = serde_json::from_slice(&closed.stdout).unwrap();
    assert_eq!(reply["error"], "unreachable");

    // Accepts the connection and never says a word.
    let mute = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = mute.local_addr().unwrap().to_string();
    let held = thread::spawn(move || mute.accept().map(|(stream, _)| stream));
    let waited = lab.fleet(&["api", "ana", &address, "me"]);
    assert_eq!(waited.status.code(), Some(7));
    let reply: Value = serde_json::from_slice(&waited.stdout).unwrap();
    assert_eq!(reply["error"], "timeout");
    drop(held);
}

#[test]
fn the_local_command_and_the_api_refuse_the_same_thing() {
    let lab = Lab::new();
    lab.rule("allow", "read");
    let locally = lab.fleet(&[
        "submit-as",
        "state",
        "ana",
        "web",
        "a",
        "rollback blog aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    ]);
    assert!(!locally.status.success());
    let (code, _) = lab.api(
        "submit",
        &json!({"agent": "web", "key": "b", "action": "rollback blog aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}),
    );
    assert_eq!(code, 2);
    let listed = lab.api("jobs", &json!({})).1;
    assert_eq!(listed, json!([]), "a refused action left a job");
}

#[test]
fn version_one_keeps_its_fields_and_their_types() {
    let lab = Lab::new();
    lab.rule("allow", "read");
    let submit = json!({"agent": "web", "key": "k", "action": "status blog"});
    let cases = [
        ("me", json!({}), json!({"principal": "string"})),
        (
            "health",
            json!({}),
            json!({"version": "string", "api": "number", "schema": "number", "controller": "string",
                   "status": "string", "agents": {"online": "number", "offline": "number"}}),
        ),
        ("submit", submit, json!({"id": "number"})),
        (
            "jobs",
            json!({}),
            json!([{"id": "number", "agent": "string", "action": "string", "key": "string",
                    "state": "string", "attempts": "number"}]),
        ),
        (
            "job",
            json!({"id": 1}),
            json!({"id": "number", "state": "string", "output": "null", "cancel_requested": "bool"}),
        ),
    ];
    for (call, body, expected) in cases {
        let (code, reply) = lab.api(call, &body);
        assert_eq!(code, 0, "{call}: {reply}");
        assert!(
            keeps(&expected, &shape(&reply)),
            "{call}: {}",
            shape(&reply)
        );
    }
    assert_eq!(lab.api("health", &json!({})).1["api"], 1);
}

#[test]
fn a_host_moves_to_another_controller_and_the_former_one_cannot_act() {
    let (former, next) = (Lab::new(), Lab::new());
    fs::create_dir(former.dir.join("host")).unwrap();
    let host = former.dir.join("host");
    let at = |name: &str| host.join(name).to_str().unwrap().to_string();
    let ok = |output: Output| {
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };
    ok(former.fleet(&["agent-keys", "host"]));
    ok(former.fleet(&["issue", "state", "host/agent.csr", "web", "host/agent.crt"]));
    let run = |seen: &str| {
        Command::new(env!("CARGO_BIN_EXE_nidril-fleet"))
            .args(["agent-run", "host", seen])
            .current_dir(&former.dir)
            .spawn()
            .unwrap()
    };
    let wait = |lab: &Lab, job: &str| {
        (0..100).any(|_| {
            thread::sleep(Duration::from_millis(50));
            ok(lab.fleet(&["job", "state", job])) == "Succeeded"
        })
    };
    let mut agent = run(&former.address);
    let job = ok(former.fleet(&["submit", "state", "web", "a", "diagnose"]));
    assert!(wait(&former, &job));
    agent.kill().unwrap();
    agent.wait().unwrap();

    // Without a request, or not known there, nothing moves.
    let moving =
        |ca: &str| former.fleet(&["agent-move", "host", "host/given.crt", ca, &next.address]);
    assert!(!moving("out/ca.crt").status.success());
    ok(former.fleet(&["agent-request", "host"]));
    let before = fs::read(at("ca.crt")).unwrap();
    ok(former.fleet(&["issue", "state", "host/next.csr", "other", "host/given.crt"]));
    fs::write(at("ca.crt"), &before).unwrap();
    assert!(!moving("out/ca.crt").status.success());
    assert_eq!(fs::read(at("ca.crt")).unwrap(), before);
    assert!(!host.join("controller").exists());

    let old_key = fs::read(at("agent.key")).unwrap();
    ok(next.fleet(&["issue", "state", &at("next.csr"), "edge", "out/edge.crt"]));
    fs::copy(next.dir.join("out/edge.crt"), at("given.crt")).unwrap();
    let authority = next.dir.join("out/ca.crt");
    ok(moving(authority.to_str().unwrap()));
    assert_ne!(fs::read(at("agent.key")).unwrap(), old_key);
    assert!(!host.join("next.key").exists());

    // The address of the service did not change: what was moved wins.
    let mut agent = run(&former.address);
    let job = ok(next.fleet(&["submit", "state", "edge", "a", "diagnose"]));
    let done = wait(&next, &job);
    let late = ok(former.fleet(&["submit", "state", "web", "b", "diagnose"]));
    thread::sleep(Duration::from_secs(1));
    let state = ok(former.fleet(&["job", "state", &late]));
    agent.kill().unwrap();
    agent.wait().unwrap();
    assert!(done);
    assert_eq!(state, "Queued");
}

#[test]
fn the_client_has_every_call_of_the_description_and_no_key() {
    let api: Value = serde_json::from_str(include_str!("../openapi.json")).unwrap();
    let made = Command::new(env!("CARGO_BIN_EXE_nidril-fleet"))
        .arg("client")
        .output()
        .unwrap();
    assert!(made.status.success());
    let text = String::from_utf8(made.stdout).unwrap();
    let calls = api["paths"].as_object().unwrap();
    for path in calls.keys() {
        let name = path.strip_prefix("/api/").unwrap();
        assert!(text.contains(&format!("    def {name}(self")), "{name}");
    }
    assert_eq!(text.matches("    def ").count(), calls.len() + 4);
    assert!(text.contains("def submit(self, agent, key, action):"));
    assert!(text.contains("before=None"));
    assert!(!text.contains('@') && !text.contains("BEGIN"));
}
