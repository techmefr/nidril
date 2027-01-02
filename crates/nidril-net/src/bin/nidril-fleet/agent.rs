use crate::{
    controller::NAME,
    files::{create_private, replace, replace_private},
    identity, Outcome,
};
use nidril_net::Agent;
use nidril_pki::{agent_tls, Keys};
use std::{
    fs, io,
    net::{SocketAddr, ToSocketAddrs},
    path::Path,
    thread,
    time::Duration,
};

const RETRY: Duration = Duration::from_secs(5);
/// Where the host answers since it was moved: it wins over the address given.
const MOVED: &str = "controller";

fn resolve(address: &str) -> Result<SocketAddr, Box<dyn std::error::Error>> {
    let found = address.to_socket_addrs()?.next();
    Ok(found.ok_or("controller address resolves to nothing")?)
}

/// Create the key where it will be used, and the request to hand over. Run
/// again, it keeps the key.
pub fn keys(dir: &Path) -> Outcome {
    make(dir, "agent")
}

/// The same for another controller, beside the identity in use.
pub fn request(dir: &Path) -> Outcome {
    make(dir, "next")
}

fn make(dir: &Path, name: &str) -> Outcome {
    let place = dir.join(format!("{name}.key"));
    let keys = match fs::read(&place) {
        Ok(der) => Keys::from_der(&der)?,
        Err(_) => {
            let keys = Keys::generate()?;
            create_private(&place, &keys.to_der())?;
            keys
        }
    };
    replace(&dir.join(format!("{name}.csr")), &keys.signing_request()?)?;
    Ok(())
}

/// Answer another controller from now on. It must know this host before anything
/// is replaced; stopped halfway, the same command finishes it.
pub fn move_to(dir: &Path, certificate: &Path, authority: &Path, address: &str) -> Outcome {
    let key = fs::read(dir.join("next.key")).map_err(|_| "ask for a request first")?;
    let keys = Keys::from_der(&key)?;
    let certificate = fs::read(certificate)?;
    let authority = fs::read(authority)?;
    let tls = agent_tls(authority.clone().into(), certificate.clone().into(), &keys)?;
    if !Agent::new(resolve(address)?, NAME, tls)?.is_known()? {
        return Err("this controller does not know this host: nothing changed".into());
    }
    replace(&dir.join(MOVED), address.as_bytes())?;
    replace(&dir.join("ca.crt"), &authority)?;
    identity::save(dir, &keys, &certificate)?;
    // The key the former controller knew goes, before the certificate that
    // makes this pair the newest.
    replace_private(&dir.join("agent.key"), &key)?;
    replace(&dir.join("agent.crt"), &certificate)?;
    replace(&dir.join("agent.csr"), &keys.signing_request()?)?;
    fs::remove_file(dir.join("next.csr"))?;
    fs::remove_file(dir.join("next.key"))?;
    Ok(())
}

pub fn run(dir: &Path, address: &str, socket: Option<&str>) -> Outcome {
    let address = match fs::read_to_string(dir.join(MOVED)) {
        Ok(moved) => resolve(moved.trim())?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => resolve(address)?,
        Err(e) => return Err(e.into()),
    };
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
