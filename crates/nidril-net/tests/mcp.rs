use nidril_net::mcp_message;
use serde_json::{json, Value};
use std::time::Duration;

fn send(message: Value, calls: &mut Vec<String>) -> Option<Value> {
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
    mcp_message(&message.to_string(), "k1", Duration::ZERO, &mut api)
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
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 10);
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
