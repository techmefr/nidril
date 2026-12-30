//! File access limited to one directory of a workload, and to a size.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    Outside,
    TooLarge,
}

/// `resolved` is the path after links were followed, as the host reports it.
pub fn may_read(scope: &str, resolved: &str, size: u64, quota: u64) -> Result<(), Refused> {
    let inside = resolved
        .strip_prefix(scope)
        .is_some_and(|rest| rest.starts_with('/'));
    if scope.is_empty() || scope == "/" || !inside || resolved.split('/').any(|p| p == "..") {
        return Err(Refused::Outside);
    }
    if size > quota {
        return Err(Refused::TooLarge);
    }
    Ok(())
}
