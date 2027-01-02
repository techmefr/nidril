//! A client written from the description of the API: what the description does
//! not say is not in it, and it holds no key.

use crate::{controller::NAME, Outcome};
use serde_json::Value;

const SCHEMA: &str = include_str!("../../../openapi.json");
const START: &str = include_str!("client.py");

pub fn print() -> Outcome {
    print!("{}", python(&serde_json::from_str(SCHEMA)?)?);
    Ok(())
}

fn python(api: &Value) -> Result<String, Box<dyn std::error::Error>> {
    let version = api["info"]["version"]
        .as_str()
        .ok_or("no version in the description")?;
    let mut text = START.replace("@VERSION@", version).replace("@NAME@", NAME);
    let paths = api["paths"].as_object().ok_or("no call is described")?;
    for call in paths.values().map(|path| &path["post"]) {
        let name = call["operationId"].as_str().ok_or("a call has no name")?;
        let summary = call["summary"].as_str().unwrap_or(name);
        let body = resolved(
            api,
            &call["requestBody"]["content"]["application/json"]["schema"],
        );
        let needed: Vec<&str> = body["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let fields = body["properties"]
            .as_object()
            .ok_or("a body has no field")?;
        let others = fields
            .keys()
            .map(String::as_str)
            .filter(|field| !needed.contains(field));
        let given: String = needed.iter().map(|field| format!(", {field}")).collect();
        let optional: String = others
            .clone()
            .map(|field| format!(", {field}=None"))
            .collect();
        let sent: Vec<String> = needed
            .iter()
            .copied()
            .chain(others)
            .map(|field| format!("\"{field}\": {field}"))
            .collect();
        text += &format!(
            "\n    def {name}(self{given}{optional}):\n        \"\"\"{summary}.\"\"\"\n        return self._call(\"{name}\", {{{}}})\n",
            sent.join(", ")
        );
    }
    Ok(text)
}

fn resolved<'a>(api: &'a Value, schema: &'a Value) -> &'a Value {
    schema["$ref"]
        .as_str()
        .and_then(|place| api.pointer(place.strip_prefix('#')?))
        .unwrap_or(schema)
}
