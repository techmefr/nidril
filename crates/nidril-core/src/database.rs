//! Upgrading and restoring databases without losing what is there.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    NoVerifiedBackup,
    NoMigrationPlan,
    WouldOverwrite,
    Destination,
    Key,
}

pub fn upgrade(verified_backup: bool, migration_plan: &[&str]) -> Result<(), Refused> {
    if !verified_backup {
        return Err(Refused::NoVerifiedBackup);
    }
    if migration_plan.is_empty() {
        return Err(Refused::NoMigrationPlan);
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Restore<'a> {
    pub destination: &'a str,
    pub key: &'a str,
    /// Said explicitly; never assumed.
    pub overwrite: bool,
}

pub fn restore(
    request: &Restore<'_>,
    existing: &[&str],
    backup_key: &str,
) -> Result<(), Refused> {
    let name = request.destination;
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(Refused::Destination);
    }
    if request.key != backup_key {
        return Err(Refused::Key);
    }
    if existing.contains(&name) && !request.overwrite {
        return Err(Refused::WouldOverwrite);
    }
    Ok(())
}
