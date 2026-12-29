use std::{fs, io, io::Write, os::unix::fs::OpenOptionsExt, path::Path};

/// Create a file only its owner can read; an existing one is never replaced.
pub fn create_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Replace a public file in one step.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let next = path.with_extension("new");
    fs::write(&next, bytes)?;
    fs::rename(next, path)
}
