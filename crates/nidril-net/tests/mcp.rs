use nidril_net::mcp_message;
use serde_json::{json, Value};
use std::time::Duration;

fn send(message: Value, calls: &mut Vec<String>) -> Option<Value> {
    send_to(message, calls, false)
}

fn send_to(message: Value, calls: &mut Vec<String>, is_acting: bool) -> Option<Value> {
    let mut api = |name: &str, body: &str| {
        calls.push(format!("{name} {body}"));
        Ok(match name {
            "submit" => (200, r#"{"id":7}"#.to_string()),
            "job" => (
                200,
                r#"{"state":"succeeded","output":"a line"}"#.to_string(),
            ),
            _ => (403, "{}".to_string()),
        })
    };
    mcp_message(
        &message.to_string(),
        "k1",
        Duration::ZERO,
        is_acting,
        &mut api,
    )
    .map(|reply| serde_json::from_str(&reply).unwrap())
}

fn tool(name: &str, arguments: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": name, "arguments": arguments } })
}

#[test]
fn logs_are_read_through_the_operator_api_and_nothing_else_is_done() {
    let mut calls = Vec::new();
    let list = send(json!({ "id": 1, "method": "tools/list" }), &mut calls).unwrap();
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 12);
    assert!(send(json!({ "method": "notifications/initialized" }), &mut calls).is_none());

    let read = send(
        tool("logs", json!({ "agent": "lab", "unit": "nginx" })),
        &mut calls,
    )
    .unwrap();
    assert_eq!(read["result"]["content"][0]["text"], "a line");
    assert!(calls[0].contains("logs nginx"), "{calls:?}");

    calls.clear();
    let read = send(
        tool("vulnerabilities", json!({ "agent": "lab", "unit": "shop" })),
        &mut calls,
    )
    .unwrap();
    assert_eq!(read["result"]["isError"], false);
    assert!(calls[0].contains("vulnerabilities shop"), "{calls:?}");

    calls.clear();
    let read = send(tool("decisions", json!({ "agent": "lab" })), &mut calls).unwrap();
    assert_eq!(read["result"]["isError"], false);
    assert!(calls[0].contains(r#""decisions""#), "{calls:?}");

    calls.clear();
    let read = send(tool("stages", json!({ "agent": "lab" })), &mut calls).unwrap();
    assert_eq!(read["result"]["isError"], false);
    assert!(calls[0].contains(r#""stages""#), "{calls:?}");

    calls.clear();
    for bad in [
        tool("accept", json!({ "agent": "lab", "unit": "shop" })),
        tool("advance", json!({ "agent": "lab", "unit": "shop" })),
        tool(
            "vulnerabilities",
            json!({ "agent": "lab", "unit": "../shop" }),
        ),
        tool("logs", json!({ "agent": "lab", "unit": "a; reboot" })),
        tool("submit", json!({ "action": "rollback blog" })),
    ] {
        let reply = send(bad, &mut calls).unwrap();
        assert_eq!(reply["result"]["isError"], true);
    }
    assert!(calls.is_empty(), "{calls:?}");
    let refused = send(tool("audit", json!({})), &mut calls).unwrap();
    assert_eq!(refused["result"]["isError"], true);
}

#[test]
fn started_to_act_it_offers_every_call_of_the_api_once() {
    let api: Value = serde_json::from_str(include_str!("../openapi.json")).unwrap();
    let mut calls = Vec::new();
    let asked = json!({ "id": 1, "method": "tools/list" });
    let list = send_to(asked, &mut calls, true).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    let named = |name: &str| tools.iter().filter(|tool| tool["name"] == name).count();
    for path in api["paths"].as_object().unwrap().keys() {
        assert_eq!(named(path.strip_prefix("/api/").unwrap()), 1, "{path}");
    }
    for tool in tools {
        assert_eq!(named(tool["name"].as_str().unwrap()), 1);
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        assert!(tool["description"].as_str().is_some_and(|d| !d.is_empty()));
    }
    let told = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap();
    assert_eq!(told("agents")["annotations"]["readOnlyHint"], true);
    assert_eq!(told("grant")["annotations"]["destructiveHint"], true);
}

#[test]
fn what_it_does_is_decided_by_the_controller() {
    let mut calls = Vec::new();
    let asked = json!({ "agent": "lab", "key": "k", "action": "restart nginx" });
    let done = send_to(tool("submit", asked), &mut calls, true).unwrap();
    assert_eq!(done["result"]["isError"], false);
    assert!(calls[0].contains("restart nginx"), "{calls:?}");
    let asked = json!({ "id": 7, "digest": "d" });
    let refused = send_to(tool("approve", asked), &mut calls, true).unwrap();
    assert_eq!(refused["result"]["isError"], true);

    calls.clear();
    for name in ["reboot", "../submit", ""] {
        let reply = send_to(tool(name, json!({})), &mut calls, true).unwrap();
        assert_eq!(reply["result"]["isError"], true, "{name}");
    }
    assert!(calls.is_empty(), "{calls:?}");
}
