use nidril_net::{mcp_message, publish_together, Patience};
use serde_json::{json, Value};
use std::{collections::BTreeMap, time::Duration};

const QUICK: Patience = Patience {
    wait: Duration::ZERO,
    answer: 2,
    start: 2,
    end: 4,
};

/// Two hosts that answer, one without applications, one away.
struct MockFleet {
    jobs: Vec<(String, String)>,
    refused: &'static str,
    /// What the builds of an application say once it was published.
    ends: BTreeMap<&'static str, &'static str>,
}

impl MockFleet {
    fn new(ends: &[(&'static str, &'static str)]) -> Self {
        Self {
            jobs: Vec::new(),
            refused: "",
            ends: ends.iter().copied().collect(),
        }
    }

    fn published(&self) -> Vec<&str> {
        let orders = self.jobs.iter().map(|(_, action)| action.as_str());
        orders
            .filter_map(|action| action.strip_prefix("publish "))
            .collect()
    }

    fn answer(&self, id: usize) -> Value {
        let (agent, action) = &self.jobs[id];
        let told = match action.as_str() {
            "capabilities" if agent == "probe" => "changes=rollback".into(),
            "capabilities" => "changes=create,label".into(),
            "declared" if agent == "lab" => {
                "shop node\nlabels=shop front,night\nlabels=api front\nlabels=blog frontend".into()
            }
            "declared" => "labels=web front".into(),
            _ => match action.strip_prefix("builds ") {
                Some(name) if self.ends[name] == "frozen" => "frozen 99 works".into(),
                Some(name) => {
                    let old = "4 succeeded live - 1 1 1\n9 failed beta - 1 1 1";
                    let was_asked = self.jobs[..id]
                        .iter()
                        .any(|(_, one)| *one == format!("publish {name}"));
                    match (was_asked, self.ends[name]) {
                        (true, end) if end != "nothing" => format!("10 {end} live - 2 2 2\n{old}"),
                        _ => old.into(),
                    }
                }
                None => "asked".into(),
            },
        };
        json!({ "state": "succeeded", "output": told })
    }

    fn call(&mut self, name: &str, body: &str) -> Result<(u16, String), String> {
        let body: Value = serde_json::from_str(body).unwrap();
        let reply = match name {
            // As the controller answers it: a plain list.
            "agents" => json!([
                { "agent": "lab", "online": true },
                { "agent": "edge", "online": true },
                { "agent": "probe", "online": true },
            ]),
            "submit" => {
                let text = |key: &str| body[key].as_str().unwrap().to_string();
                let action = text("action");
                if !self.refused.is_empty() && action == self.refused {
                    return Ok((403, "{}".into()));
                }
                self.jobs.push((text("agent"), action));
                json!({ "id": self.jobs.len() - 1 })
            }
            _ => self.answer(usize::try_from(body["id"].as_u64().unwrap()).unwrap()),
        };
        Ok((200, reply.to_string()))
    }

    fn publish(&mut self, label: &str) -> Result<(String, bool), String> {
        publish_together(label, "k", QUICK, &mut |name, body| self.call(name, body))
    }
}

#[test]
fn three_labelled_services_make_three_jobs_and_one_that_fails_stops_nobody() {
    let ends = [
        ("shop", "succeeded"),
        ("api", "failed"),
        ("web", "succeeded"),
    ];
    let mut fleet = MockFleet::new(&ends);
    let (told, is_whole) = fleet.publish("front").unwrap();
    assert_eq!(
        told,
        "shop lab succeeded\napi lab failed\nweb edge succeeded\n2 succeeded, 1 did not"
    );
    assert!(!is_whole);
    assert_eq!(fleet.published(), ["shop", "api", "web"]);
}

#[test]
fn only_what_bears_the_whole_label_is_published() {
    let mut fleet = MockFleet::new(&[("shop", "skipped")]);
    let (told, is_whole) = fleet.publish("night").unwrap();
    assert_eq!(told, "shop lab succeeded\n1 succeeded, 0 did not");
    assert!(is_whole);
    assert!(fleet.publish("fron").unwrap_err().contains("nothing bears"));
    for label in ["", "front night", "Front", "a,b"] {
        assert!(fleet.publish(label).is_err(), "{label}");
    }
    assert_eq!(fleet.published(), ["shop"]);
}

#[test]
fn what_did_not_start_is_never_said_to_be_done() {
    let ends = [("shop", "frozen"), ("api", "nothing"), ("web", "running")];
    let mut fleet = MockFleet::new(&ends);
    fleet.refused = "publish web";
    let (told, _) = fleet.publish("front").unwrap();
    assert!(
        told.contains("shop lab frozen\napi lab not_started\nweb edge refused\n0 succeeded"),
        "{told}"
    );
    // A frozen application is not even asked.
    assert_eq!(fleet.published(), ["api"]);

    fleet.refused = "";
    let (told, _) = fleet.publish("front").unwrap();
    assert!(told.contains("web edge unfinished"), "{told}");

    // A host that does not say what it has may have some under this label.
    fleet.refused = "capabilities";
    assert!(fleet
        .publish("front")
        .unwrap_err()
        .contains("edge did not answer"));
}

#[test]
fn an_assistant_publishes_together_only_when_it_may_act() {
    let ask = json!({ "id": 1, "method": "tools/call",
        "params": { "name": "publish_together", "arguments": { "label": "night" } } });
    for is_acting in [false, true] {
        let mut fleet = MockFleet::new(&[("shop", "succeeded")]);
        let mut call = |name: &str, body: &str| fleet.call(name, body);
        let reply = mcp_message(&ask.to_string(), "k", Duration::ZERO, is_acting, &mut call);
        let reply: Value = serde_json::from_str(&reply.unwrap()).unwrap();
        assert_eq!(reply["result"]["isError"], !is_acting, "{reply}");
        assert_eq!(fleet.published().len(), usize::from(is_acting));
    }
}
