//! Publishing in one go what bears the same label, on every host. Each
//! application has its own order, its own right, its own job and its own outcome.

use crate::Call;
use serde_json::{json, Value};
use std::{collections::BTreeMap, time::Duration};

/// How long an order is followed: a build of several minutes is not a failure.
#[derive(Clone, Copy)]
pub struct Patience {
    pub wait: Duration,
    /// For a host to answer a question.
    pub answer: u32,
    /// For a publication to appear once it was asked.
    pub start: u32,
    /// For it to end.
    pub end: u32,
}

impl Patience {
    /// Half an hour for a build, asked about every five seconds.
    pub const USUAL: Self = Self {
        wait: Duration::from_secs(5),
        answer: 12,
        start: 12,
        end: 360,
    };
    /// A minute, in turns of half a second, for someone who can look again.
    pub const SHORT: Self = Self {
        wait: Duration::from_millis(500),
        answer: 60,
        start: 60,
        end: 120,
    };
}

struct Order {
    agent: String,
    name: String,
    /// The newest publication before this one.
    last: u64,
    outcome: Option<&'static str>,
}

struct Asker<'a, 'b> {
    call: &'a mut Call<'b>,
    key: &'a str,
    asked: u64,
    patience: Patience,
}

impl Asker<'_, '_> {
    fn api(&mut self, name: &str, body: &Value) -> Result<Value, String> {
        let (status, reply) = (self.call)(name, &body.to_string())?;
        if status != 200 {
            return Err(format!("{name} refused with status {status}"));
        }
        serde_json::from_str(&reply).map_err(|_| "unreadable answer".into())
    }

    /// The state an action ends in, and what the host said.
    fn order(&mut self, agent: &str, action: &str) -> Result<(String, String), String> {
        self.asked += 1;
        let key = format!("{}-{}", self.key, self.asked);
        let asked = json!({ "agent": agent, "key": key, "action": action });
        let id = self.api("submit", &asked)?["id"].clone();
        for _ in 0..self.patience.answer {
            let job = self.api("job", &json!({ "id": id }))?;
            let state = job["state"].as_str().unwrap_or_default();
            if !matches!(state, "requested" | "planned" | "queued" | "running") {
                let output = job["output"].as_str().unwrap_or_default();
                return Ok((state.into(), output.into()));
            }
            std::thread::sleep(self.patience.wait.min(Duration::from_secs(1)));
        }
        Ok(("unfinished".into(), String::new()))
    }

    fn read(&mut self, agent: &str, action: &str) -> Option<String> {
        let (state, output) = self.order(agent, action).ok()?;
        (state == "succeeded").then_some(output)
    }
}

/// The publications of the live release, by number, with their state.
fn builds(output: &str) -> BTreeMap<u64, &str> {
    let lines = output
        .lines()
        .map(|line| line.split(' ').collect::<Vec<_>>());
    lines
        .filter_map(|words| match words[..] {
            [id, state, "live", _, _, _, _] => Some((id.parse().ok()?, state)),
            _ => None,
        })
        .collect()
}

/// The applications of a host that bear this label.
fn labelled(declared: &str, label: &str) -> Vec<String> {
    let lines = declared
        .lines()
        .filter_map(|line| line.strip_prefix("labels=")?.split_once(' '));
    lines
        .filter(|(_, labels)| labels.split(',').any(|one| one == label))
        .map(|(name, _)| name.into())
        .collect()
}

/// Asks for it, unless it is known that nothing would come out of it.
fn start(asker: &mut Asker<'_, '_>, agent: &str, name: String) -> Order {
    let mut order = Order {
        agent: agent.into(),
        name,
        last: 0,
        outcome: None,
    };
    let Some(before) = asker.read(agent, &format!("builds {}", order.name)) else {
        order.outcome = Some("unread");
        return order;
    };
    if before.starts_with("frozen ") {
        order.outcome = Some("frozen");
        return order;
    }
    order.last = builds(&before).keys().last().copied().unwrap_or(0);
    order.outcome = match asker.order(agent, &format!("publish {}", order.name)) {
        Ok((state, _)) if state == "succeeded" => None,
        Ok((state, _)) if state == "awaiting_approval" => Some("awaiting_approval"),
        Ok(_) => Some("failed"),
        Err(_) => Some("refused"),
    };
    order
}

/// The one that answers this order is the first newer than what there was.
fn follow(asker: &mut Asker<'_, '_>, order: &mut Order, turn: u32) {
    let Some(now) = asker.read(&order.agent, &format!("builds {}", order.name)) else {
        return;
    };
    let state = builds(&now)
        .range(order.last + 1..)
        .next()
        .map(|(_, state)| (*state).to_string());
    order.outcome = match state.as_deref() {
        Some("succeeded" | "skipped") => Some("succeeded"),
        Some("failed") => Some("failed"),
        Some("cancelled") => Some("cancelled"),
        Some("unknown") => Some("unknown"),
        None if turn >= asker.patience.start => Some("not_started"),
        _ => None,
    };
}

/// One line for each application, then how many went well. The second value
/// says whether all of them did.
///
/// # Errors
/// When the hosts cannot be listed, or when nothing bears this label.
pub fn publish_together(
    label: &str,
    key: &str,
    patience: Patience,
    call: &mut Call<'_>,
) -> Result<(String, bool), String> {
    let is_plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    if label.is_empty() || !label.bytes().all(is_plain) {
        return Err("a label is a plain word".into());
    }
    let mut asker = Asker {
        call,
        key,
        asked: 0,
        patience,
    };
    let hosts = asker.api("agents", &json!({}))?;
    let hosts = hosts["agents"].as_array().cloned().unwrap_or_default();
    let mut silent = Vec::new();
    let mut found = Vec::new();
    for host in &hosts {
        let Some(agent) = host["agent"].as_str() else {
            continue;
        };
        // Nothing is waited for from a host that is away: it is said instead.
        let can = match host["online"].as_bool() {
            Some(true) => asker.read(agent, "capabilities"),
            _ => None,
        };
        let Some(can) = can else {
            silent.push(agent.to_string());
            continue;
        };
        let changes = can.lines().find_map(|line| line.strip_prefix("changes="));
        if !changes.is_some_and(|all| all.split(',').any(|one| one == "label")) {
            continue;
        }
        match asker.read(agent, "declared") {
            Some(declared) => found.extend(
                labelled(&declared, label)
                    .into_iter()
                    .map(|name| (agent.to_string(), name)),
            ),
            None => silent.push(agent.to_string()),
        }
    }
    let unread = silent
        .iter()
        .map(|agent| format!("{agent} did not answer: what it has under this label is not known\n"))
        .collect::<String>();
    if found.is_empty() {
        return Err(format!("{unread}nothing bears the label {label}"));
    }
    let mut orders: Vec<Order> = found
        .into_iter()
        .map(|(agent, name)| start(&mut asker, &agent, name))
        .collect();
    for turn in 0..patience.end {
        if orders.iter().all(|order| order.outcome.is_some()) {
            break;
        }
        std::thread::sleep(patience.wait);
        for order in orders.iter_mut().filter(|order| order.outcome.is_none()) {
            follow(&mut asker, order, turn);
        }
    }
    let lines: String = orders
        .iter()
        .map(|order| {
            let outcome = order.outcome.unwrap_or("unfinished");
            format!("{} {} {outcome}\n", order.name, order.agent)
        })
        .collect();
    let done = orders
        .iter()
        .filter(|order| order.outcome == Some("succeeded"))
        .count();
    let rest = orders.len() - done;
    let is_whole = rest == 0 && silent.is_empty();
    Ok((
        format!("{lines}{unread}{done} succeeded, {rest} did not"),
        is_whole,
    ))
}
