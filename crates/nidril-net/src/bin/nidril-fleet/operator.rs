//! Registering operators on the controller's host, and calling the API from
//! an operator's machine.

use crate::{
    controller::{authority, record, validity, LEAF_DAYS, NAME},
    files::{create_private, replace},
    Outcome,
};
use aws_lc_rs::rand;
use nidril_net::{is_network_list, serve_console, AgentError, Controller, Operator, Patience};
use nidril_pki::{agent_tls, Keys, Role};
use nidril_store::Store;
use std::{
    fs,
    io::{ErrorKind, Write},
    net::{TcpListener, ToSocketAddrs},
    path::Path,
};
use time::{Duration, OffsetDateTime};

/// Create the key where it will be used. Run again, it keeps the key.
pub fn keys(dir: &Path) -> Outcome {
    let keys = match fs::read(dir.join("operator.key")) {
        Ok(der) => Keys::from_der(&der)?,
        Err(_) => {
            let keys = Keys::generate()?;
            create_private(&dir.join("operator.key"), &keys.to_der())?;
            keys
        }
    };
    replace(&dir.join("operator.csr"), &keys.signing_request()?)?;
    Ok(())
}

pub fn add(
    dir: &Path,
    request: &Path,
    principal: &str,
    out: &Path,
    days: i64,
    networks: Option<&str>,
) -> Outcome {
    if !(1..=LEAF_DAYS).contains(&days) {
        return Err(format!("a certificate lasts 1 to {LEAF_DAYS} days").into());
    }
    if networks.is_some_and(|networks| !is_network_list(networks)) {
        return Err("networks are written as 192.0.2.7 or 10.0.0.0/8, separated by commas".into());
    }
    let now = OffsetDateTime::now_utc();
    let certificate = authority(dir)?.issue(
        &fs::read(request)?,
        principal,
        Role::Operator,
        validity(now, days),
    )?;
    let expires = u64::try_from((now + Duration::days(days)).unix_timestamp())?;
    let mut store = Store::open(&dir.join("state.db"))?;
    record(
        &mut store,
        "operator-add",
        principal,
        &match networks {
            Some(networks) => format!("certificate until {expires}, from {networks}"),
            None => format!("certificate until {expires}"),
        },
    )?;
    Controller::new(store).add_operator(&certificate, principal, expires, networks)?;
    replace(out, &certificate)?;
    replace(
        &out.with_file_name("ca.crt"),
        &authority(dir)?.certificate(),
    )?;
    Ok(())
}

/// Operators whose last certificate ends within these days, or has ended.
pub fn ending(dir: &Path, days: u32) -> Outcome {
    let soon = OffsetDateTime::now_utc() + Duration::days(i64::from(days));
    let soon = u64::try_from(soon.unix_timestamp())?;
    for (principal, end) in Store::open(&dir.join("state.db"))?.operators()? {
        if end < soon {
            println!("{principal} {end}");
        }
    }
    Ok(())
}

pub fn revoke(dir: &Path, principal: &str) -> Outcome {
    let mut store = Store::open(&dir.join("state.db"))?;
    record(&mut store, "operator-revoke", principal, "")?;
    Controller::new(store).remove_operator(principal)?;
    Ok(())
}

pub fn connect(dir: &Path, address: &str) -> Result<Operator, Box<dyn std::error::Error>> {
    let address = address
        .to_socket_addrs()?
        .next()
        .ok_or("controller address resolves to nothing")?;
    let keys = Keys::from_der(&fs::read(dir.join("operator.key"))?)?;
    let tls = agent_tls(
        fs::read(dir.join("ca.crt"))?.into(),
        fs::read(dir.join("operator.crt"))?.into(),
        &keys,
    )?;
    Ok(Operator::new(address, NAME, tls)?)
}

/// Print one JSON answer and end with a code a script can rely on: 0 done,
/// 2 refused, 3 not found, 4 not possible now, 5 bad request, 6 controller
/// unreachable, 7 no answer in time (the call may have been applied), 1 other.
pub fn call(dir: &Path, address: &str, call: &str, body: &str) -> Outcome {
    let (status, reply) = match connect(dir, address)?.call(call, body) {
        Ok(answer) => answer,
        Err(AgentError::Io(e)) => {
            let (code, error) = match e.kind() {
                ErrorKind::TimedOut | ErrorKind::WouldBlock => (7, "timeout"),
                _ => (6, "unreachable"),
            };
            println!("{{\"error\":\"{error}\"}}");
            std::process::exit(code);
        }
        Err(e) => return Err(e.into()),
    };
    let (code, error) = match status {
        200 => {
            println!("{reply}");
            return Ok(());
        }
        401 | 403 => (2, "refused"),
        404 => (3, "not_found"),
        409 => (4, "conflict"),
        400 => (5, "bad_request"),
        _ => (1, "failed"),
    };
    println!("{{\"error\":\"{error}\",\"status\":{status}}}");
    std::process::exit(code);
}

/// Publish what bears this label, on every host, and follow each to its end.
pub fn publish(dir: &Path, address: &str, label: &str) -> Outcome {
    let operator = connect(dir, address)?;
    let mut call = |name: &str, body: &str| operator.call(name, body).map_err(|e| e.to_string());
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let key = format!("publish-{started}");
    let (told, is_whole) = nidril_net::publish_together(label, &key, Patience::USUAL, &mut call)?;
    println!("{told}");
    if !is_whole {
        return Err("not everything was published".into());
    }
    Ok(())
}

/// The web console on this machine, for this operator only.
pub fn console(dir: &Path, address: &str, port: u16) -> Outcome {
    let operator = connect(dir, address)?;
    let mut secret = [0; 32];
    rand::fill(&mut secret).map_err(|_| "no randomness available")?;
    let token: String = secret.iter().map(|b| format!("{b:02x}")).collect();
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let address = listener.local_addr()?;
    println!("open http://{address}/#token={token}");
    serve_console(listener, operator, &token, dir.join("services.json"))?;
    Ok(())
}

/// Serve an assistant on standard input and output, as this operator. It acts
/// only when told so at start.
pub fn mcp(dir: &Path, address: &str, is_acting: bool) -> Outcome {
    let operator = connect(dir, address)?;
    let mut call = |name: &str, body: &str| operator.call(name, body).map_err(|e| e.to_string());
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let mut out = std::io::stdout();
    for (number, line) in std::io::stdin().lines().enumerate() {
        let key = format!("mcp-{started}-{number}");
        let wait = std::time::Duration::from_millis(500);
        if let Some(reply) = nidril_net::mcp_message(&line?, &key, wait, is_acting, &mut call) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}
