//! Registering operators on the controller's host, and calling the API from
//! an operator's machine.

use crate::{
    controller::{authority, record, validity, LEAF_DAYS, NAME},
    files::{create_private, replace},
    Outcome,
};
use aws_lc_rs::rand;
use nidril_net::{serve_console, Controller, Operator};
use nidril_pki::{agent_tls, Keys, Role};
use nidril_store::Store;
use std::{
    fs,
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

pub fn add(dir: &Path, request: &Path, principal: &str, out: &Path, days: i64) -> Outcome {
    if !(1..=LEAF_DAYS).contains(&days) {
        return Err(format!("a certificate lasts 1 to {LEAF_DAYS} days").into());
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
        &format!("certificate until {expires}"),
    )?;
    Controller::new(store).add_operator(&certificate, principal, expires)?;
    replace(out, &certificate)?;
    replace(
        &out.with_file_name("ca.crt"),
        &authority(dir)?.certificate(),
    )?;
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

/// Print the JSON answer; anything but success is an error.
pub fn call(dir: &Path, address: &str, call: &str, body: &str) -> Outcome {
    let (status, reply) = connect(dir, address)?.call(call, body)?;
    println!("{reply}");
    if status != 200 {
        return Err(format!("the controller answered {status}").into());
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
