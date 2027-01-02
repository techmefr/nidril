//! A Model Context Protocol server over standard input, for one operator. It
//! only reads, unless it is started to act: then it offers every call of the API.
//! Either way the controller decides, as for anything else that operator asks.

use crate::{publish_together, Patience};
use serde_json::{json, Value};
use std::time::Duration;

/// One API call: the name and the body in, the status and the body out.
pub type Call<'a> = dyn FnMut(&str, &str) -> Result<(u16, String), String> + 'a;

const PATIENCE: u32 = 60;
const SCHEMA: &str = include_str!("../openapi.json");

/// What changes nothing, among the calls of the API.
const READS: [&str; 12] = [
    "schema", "me", "health", "agents", "jobs", "job", "rules", "members", "boards", "flaws",
    "projects", "audit",
];

/// A tool for each call of the API, read from its own description: none is forgotten.
fn api_tools() -> Vec<Value> {
    let api: Value = serde_json::from_str(SCHEMA).unwrap_or_default();
    let Some(paths) = api["paths"].as_object() else {
        return Vec::new();
    };
    paths
        .values()
        .map(|path| {
            let call = &path["post"];
            let asked = &call["requestBody"]["content"]["application/json"]["schema"];
            let named = asked["$ref"]
                .as_str()
                .and_then(|name| name.strip_prefix('#'));
            let schema = named.and_then(|name| api.pointer(name)).unwrap_or(asked);
            let name = call["operationId"].as_str().unwrap_or_default();
            let is_read = READS.contains(&name);
            json!({
                "name": name,
                "description": call["summary"],
                "inputSchema": schema,
                "annotations": { "readOnlyHint": is_read, "destructiveHint": !is_read },
            })
        })
        .collect()
}

fn offered(is_acting: bool) -> Value {
    let mut all = tools();
    let Some(list) = all.as_array_mut().filter(|_| is_acting) else {
        return all;
    };
    list.push(json!({
        "name": "publish_together",
        "description": "Publish every application that bears a label, on all hosts, with the outcome of each. One still unfinished after a minute is told so: read its builds later",
        "inputSchema": { "type": "object", "required": ["label"],
            "properties": { "label": { "type": "string" } } },
        "annotations": { "readOnlyHint": false, "destructiveHint": true },
    }));
    let calls = api_tools();
    list.retain(|tool| calls.iter().all(|call| call["name"] != tool["name"]));
    list.extend(calls);
    all
}

fn is_call(name: &str) -> bool {
    api_tools().iter().any(|call| call["name"] == name)
}

fn tools() -> Value {
    let none = json!({ "type": "object", "properties": {} });
    json!([
        { "name": "agents", "description": "Hosts and their state", "inputSchema": none },
        { "name": "jobs", "description": "Recent jobs", "inputSchema": none },
        { "name": "audit", "description": "Recent decisions", "inputSchema": none },
        { "name": "flaws",
          "description": "Where the correction of each known flaw stands, and who is in charge",
          "inputSchema": none },
        { "name": "projects",
          "description": "Projects, environments and services, with their names, tags, quotas and identifiers",
          "inputSchema": none },
        { "name": "inspect",
          "description": "State and resource use of a declared service on a host",
          "inputSchema": { "type": "object", "required": ["agent", "unit"],
            "properties": { "agent": { "type": "string" }, "unit": { "type": "string" } } } },
        { "name": "ports", "description": "Listening TCP ports of a host",
          "inputSchema": { "type": "object", "required": ["agent"],
            "properties": { "agent": { "type": "string" } } } },
        { "name": "capabilities", "description": "What a host accepts to show and change",
          "inputSchema": { "type": "object", "required": ["agent"],
            "properties": { "agent": { "type": "string" } } } },
        { "name": "decisions",
          "description": "Flaws put off or accepted on a host, and whether each decision still stands",
          "inputSchema": { "type": "object", "required": ["agent"],
            "properties": { "agent": { "type": "string" } } } },
        { "name": "stages",
          "description": "Releases shown to a growing share of the visitors on a host, with the errors and delays of both versions",
          "inputSchema": { "type": "object", "required": ["agent"],
            "properties": { "agent": { "type": "string" } } } },
        { "name": "pages",
          "description": "Old releases a host keeps for the pages they served, and until when",
          "inputSchema": { "type": "object", "required": ["agent"],
            "properties": { "agent": { "type": "string" } } } },
        { "name": "copies",
          "description": "Copies of pages a host answers with, and those that could not be made again",
          "inputSchema": { "type": "object", "required": ["agent"],
            "properties": { "agent": { "type": "string" } } } },
        { "name": "logs",
          "description": "Last journal lines of a declared service on a host",
          "inputSchema": { "type": "object", "required": ["agent", "unit"],
            "properties": { "agent": { "type": "string" }, "unit": { "type": "string" } } } },
        { "name": "vulnerabilities",
          "description": "Known vulnerabilities of an application on a host, most urgent first",
          "inputSchema": { "type": "object", "required": ["agent", "unit"],
            "properties": { "agent": { "type": "string" },
              "unit": { "type": "string", "description": "The application, as capabilities lists it under scanned" } } } }
    ])
}

fn ask(call: &mut Call<'_>, name: &str, body: &Value) -> Result<Value, String> {
    let (status, reply) = call(name, &body.to_string())?;
    if status != 200 {
        return Err(format!("{name} refused with status {status}"));
    }
    serde_json::from_str(&reply).map_err(|_| "unreadable answer".into())
}

/// The queued action behind a reading tool: nothing but these.
fn action(tool: &str, arguments: &Value) -> Result<String, String> {
    if matches!(
        tool,
        "ports" | "capabilities" | "decisions" | "stages" | "pages" | "copies"
    ) {
        return Ok(tool.into());
    }
    let unit = arguments["unit"].as_str().ok_or("unit is required")?;
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if unit.is_empty() || !unit.chars().all(plain) {
        return Err("a unit is a plain service name".into());
    }
    Ok(format!("{tool} {unit}"))
}

fn read(
    call: &mut Call<'_>,
    tool: &str,
    arguments: &Value,
    key: &str,
    wait: Duration,
) -> Result<String, String> {
    let agent = arguments["agent"].as_str().ok_or("agent is required")?;
    let asked = json!({ "agent": agent, "key": key, "action": action(tool, arguments)? });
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

/// A host, an application or a visitor may have written this. What would move
/// the cursor, turn the text around or show nothing at all is made visible: a
/// person reads the same thing as the assistant.
fn visible(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .map(|c| match c {
            '\n' | '\t' => c,
            '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            | '\u{e0000}'..='\u{e01ef}' => char::REPLACEMENT_CHARACTER,
            c if c.is_control() => char::REPLACEMENT_CHARACTER,
            c => c,
        })
        .collect()
}

/// Answer one message. Notifications get no answer. `key` must be new for each
/// message, so that reading twice reads twice.
pub fn mcp_message(
    line: &str,
    key: &str,
    wait: Duration,
    is_acting: bool,
    call: &mut Call<'_>,
) -> Option<String> {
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
        Some("tools/list") => json!({ "tools": offered(is_acting) }),
        Some("tools/call") => {
            let params = &message["params"];
            let done = match params["name"].as_str() {
                Some(
                    tool @ ("logs" | "inspect" | "ports" | "capabilities" | "vulnerabilities"
                    | "decisions" | "stages" | "pages" | "copies"),
                ) => read(call, tool, &params["arguments"], key, wait),
                Some("publish_together") if is_acting => {
                    let label = params["arguments"]["label"].as_str().unwrap_or_default();
                    let patience = Patience {
                        wait,
                        ..Patience::SHORT
                    };
                    publish_together(label, key, patience, call).map(|(told, _)| told)
                }
                Some(name) if is_acting && is_call(name) => {
                    let body = params.get("arguments").cloned().unwrap_or(json!({}));
                    ask(call, name, &body).map(|answer| answer.to_string())
                }
                Some(name @ ("agents" | "jobs" | "flaws" | "projects" | "audit")) => {
                    ask(call, name, &json!({})).map(|answer| answer.to_string())
                }
                _ => Err("unknown tool".into()),
            };
            let (text, failed) = match done {
                Ok(text) => (text, false),
                Err(text) => (text, true),
            };
            json!({ "content": [{ "type": "text", "text": visible(&text) }], "isError": failed })
        }
        _ => return Some(failure(id, -32601, "unknown method")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
}

fn failure(id: &Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}
