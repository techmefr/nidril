//! The agent's current key and certificate. A renewed pair lives in one file, so
//! a stop never leaves a key beside the wrong certificate.

use crate::files::replace_private;
use nidril_pki::Keys;
use std::{fs, io, path::Path};

const RENEWED: &str = "agent.identity";

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unreadable identity file")
}

pub fn save(dir: &Path, keys: &Keys, certificate: &[u8]) -> io::Result<()> {
    let key = keys.to_der();
    let length = u32::try_from(key.len()).map_err(|_| invalid())?;
    let mut bytes = length.to_be_bytes().to_vec();
    bytes.extend_from_slice(&key);
    bytes.extend_from_slice(certificate);
    replace_private(&dir.join(RENEWED), &bytes)
}

/// A certificate installed by hand after the last renewal takes over.
fn renewed(dir: &Path) -> io::Result<bool> {
    let modified = |name: &str| fs::metadata(dir.join(name)).and_then(|m| m.modified());
    match modified(RENEWED) {
        Ok(at) => Ok(at >= modified("agent.crt")?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn load(dir: &Path) -> Result<(Keys, Vec<u8>), Box<dyn std::error::Error>> {
    if !renewed(dir)? {
        let keys = Keys::from_der(&fs::read(dir.join("agent.key"))?)?;
        return Ok((keys, fs::read(dir.join("agent.crt"))?));
    }
    let bytes = fs::read(dir.join(RENEWED))?;
    let (length, rest) = bytes.split_first_chunk::<4>().ok_or_else(invalid)?;
    let length = usize::try_from(u32::from_be_bytes(*length))?;
    if length > rest.len() {
        return Err(invalid().into());
    }
    let (key, certificate) = rest.split_at(length);
    Ok((Keys::from_der(key)?, certificate.to_vec()))
}
