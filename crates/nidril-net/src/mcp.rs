//! A Model Context Protocol server over standard input, for one operator. It
//! only reads: what it may see is what that operator may see.

use serde_json::{json, Value};
use std::time::Duration;

/// One API call: the name and the body in, the status and the body out.
pub type Call<'a> = dyn FnMut(&str, &str) -> Result<(u16, String), String> + 'a;

const PATIENCE: u32 = 60;

fn tools() -> Value {
    let none = json!({ "type": "object", "properties": {} });
    json!([
        { "name": "agents", "description": "Hosts and their state", "inputSchema": none },
        { "name": "jobs", "description": "Recent jobs", "inputSchema": none },
        { "name": "audit", "description": "Recent decisions", "inputSchema": none },
        { "name": "logs",
          "description": "Last journal lines of a declared service on a host",
          "inputSchema": { "type": "object", "required": ["agent", "unit"],
            "properties": { "agent": { "type": "string" }, "unit": { "type": "string" } } } }
    ])
}

fn ask(call: &mut Call<'_>, name: &str, body: &Value) -> Result<Value, String> {
    let (status, reply) = call(name, &body.to_string())?;
    if status != 200 {
        return Err(format!("{name} refused with status {status}"));
    }
    serde_json::from_str(&reply).map_err(|_| "unreadable answer".into())
}

fn logs(
    call: &mut Call<'_>,
    arguments: &Value,
    key: &str,
    wait: Duration,
) -> Result<String, String> {
    let (Some(agent), Some(unit)) = (arguments["agent"].as_str(), arguments["unit"].as_str())
    else {
        return Err("agent and unit are required".into());
    };
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if unit.is_empty() || !unit.chars().all(plain) {
        return Err("a unit is a plain service name".into());
    }
    let asked = json!({ "agent": agent, "key": key, "action": format!("logs {unit}") });
    let id = ask(call, "submit", &asked)?["id"].clone();
    for _ in 0..PATIENCE {
        let job = ask(call, "job", &json!({ "id": id }))?;
        let output = job["output"].as_str().unwrap_or_default().to_string();
        match job["state"].as_str() {
            Some("succeeded") => return Ok(output),
            Some("failed" | "cancelled" | "unknown") => {
                return Err(format!("not read: {output}"));
            }
            _ => std::thread::sleep(wait),
        }
    }
    Err(format!("no answer yet, see job {id}"))
}

/// Answer one message. Notifications get no answer. `key` must be new for each
/// message, so that reading twice reads twice.
pub fn mcp_message(line: &str, key: &str, wait: Duration, call: &mut Call<'_>) -> Option<String> {
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return Some(failure(&Value::Null, -32700, "not JSON"));
    };
    let id = message.get("id")?;
    let result = match message["method"].as_str() {
        Some("initialize") => json!({
            "protocolVersion": message["params"]["protocolVersion"]
                .as_str()
                .unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "nidril", "version": env!("CARGO_PKG_VERSION") },
        }),
        Some("ping") => json!({}),
        Some("tools/list") => json!({ "tools": tools() }),
        Some("tools/call") => {
            let params = &message["params"];
            let done = match params["name"].as_str() {
                Some("logs") => logs(call, &params["arguments"], key, wait),
                Some(name @ ("agents" | "jobs" | "audit")) => {
                    ask(call, name, &json!({})).map(|answer| answer.to_string())
                }
                _ => Err("unknown tool".into()),
            };
            let (text, failed) = match done {
                Ok(text) => (text, false),
                Err(text) => (text, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        _ => return Some(failure(id, -32601, "unknown method")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
}

fn failure(id: &Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}
