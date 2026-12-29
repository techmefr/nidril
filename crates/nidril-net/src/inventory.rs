//! What an agent says about its host. The controller keeps only the fields it
//! knows, with plain values: the text comes from another machine.

use std::{fs, thread};

const FIELDS: [&str; 10] = [
    "host",
    "os",
    "arch",
    "kernel",
    "version",
    "cpus",
    "load",
    "memory_kb",
    "memory_free_kb",
    "disk_free_percent",
];
const MAX_VALUE: usize = 64;

fn first_word(path: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    text.split_whitespace().next().map(str::to_string)
}

fn memory(name: &str) -> Option<String> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find_map(|line| line.strip_prefix(name))?;
    line.split_whitespace().next().map(str::to_string)
}

fn disk_free() -> Option<String> {
    let disk = rustix::fs::statvfs("/").ok()?;
    let percent = disk
        .f_bavail
        .saturating_mul(100)
        .checked_div(disk.f_blocks)?;
    Some(percent.to_string())
}

/// Whatever cannot be read is left out.
pub fn collect() -> String {
    let values = [
        first_word("/proc/sys/kernel/hostname"),
        Some(std::env::consts::OS.to_string()),
        Some(std::env::consts::ARCH.to_string()),
        first_word("/proc/sys/kernel/osrelease"),
        Some(env!("CARGO_PKG_VERSION").to_string()),
        thread::available_parallelism().ok().map(|n| n.to_string()),
        first_word("/proc/loadavg"),
        memory("MemTotal:"),
        memory("MemAvailable:"),
        disk_free(),
    ];
    FIELDS
        .iter()
        .zip(values)
        .filter_map(|(name, value)| value.map(|value| format!("{name}={value}\n")))
        .collect()
}

/// Keep known fields with short, plain values; one line each.
pub fn clean(text: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._+-".contains(c);
    FIELDS
        .iter()
        .filter_map(|field| {
            let value = text.lines().find_map(|line| {
                let (name, value) = line.split_once('=')?;
                (name == *field).then_some(value)
            })?;
            let fits = !value.is_empty() && value.len() <= MAX_VALUE && value.chars().all(plain);
            fits.then(|| format!("{field}={value}\n"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_fields_with_plain_values_are_kept() {
        let long = "a".repeat(MAX_VALUE + 1);
        let text = format!("os=linux\nshell=sh\nhost=a b\nkernel={long}\narch=x86_64\nos=other");
        assert_eq!(clean(&text), "os=linux\narch=x86_64\n");
    }

    #[test]
    fn what_this_host_reports_survives_cleaning() {
        let report = collect();
        for field in ["os=", "memory_kb=", "disk_free_percent="] {
            assert!(report.contains(field), "{report}");
        }
        assert_eq!(clean(&report), report);
    }
}
