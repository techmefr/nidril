use crate::{
    controller::NAME,
    files::{create_private, replace},
    identity, Outcome,
};
use nidril_net::Agent;
use nidril_pki::{agent_tls, Keys};
use std::{fs, io, net::ToSocketAddrs, path::Path, thread, time::Duration};

const RETRY: Duration = Duration::from_secs(5);

/// Create the key where it will be used, and the request to hand over. Run
/// again, it keeps the key.
pub fn keys(dir: &Path) -> Outcome {
    let keys = match fs::read(dir.join("agent.key")) {
        Ok(der) => Keys::from_der(&der)?,
        Err(_) => {
            let keys = Keys::generate()?;
            create_private(&dir.join("agent.key"), &keys.to_der())?;
            keys
        }
    };
    replace(&dir.join("agent.csr"), &keys.signing_request()?)?;
    Ok(())
}

pub fn run(dir: &Path, address: &str, socket: Option<&str>) -> Outcome {
    let address = address
        .to_socket_addrs()?
        .next()
        .ok_or("controller address resolves to nothing")?;
    let (keys, certificate) = identity::load(dir)?;
    let authority = fs::read(dir.join("ca.crt"))?;
    let tls = agent_tls(authority.clone().into(), certificate.into(), &keys)?;
    let home = dir.to_path_buf();
    let mut agent = Agent::new(address, NAME, tls)?.with_renewal(move |keys, certificate| {
        identity::save(&home, keys, certificate)?;
        agent_tls(authority.clone().into(), certificate.clone(), keys).map_err(io::Error::other)
    });
    if let Some(socket) = socket {
        agent = agent.with_executor(socket.into());
    }
    loop {
        if let Err(e) = agent.run_once() {
            eprintln!("{e}");
            thread::sleep(RETRY);
        }
    }
}
