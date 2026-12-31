//! What an agent says about its host. The controller keeps only the fields it
//! knows, with plain values: the text comes from another machine.

use std::{fs, path::Path, process::Command, thread};

const FIELDS: [&str; 12] = [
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
    "failed_units",
    "reboot",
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

/// "required" when the kernel that booted is not the one of the current system.
/// Nothing is said on a host that is not NixOS.
fn reboot(run: &Path) -> Option<String> {
    let kernel = |system: &str| fs::canonicalize(run.join(system).join("kernel")).ok();
    let said = if kernel("booted-system")? == kernel("current-system")? {
        "no"
    } else {
        "required"
    };
    Some(said.to_string())
}

/// The units that crashed, joined by "+"; "none" when all is well.
fn failed_units() -> Option<String> {
    let output = Command::new("systemctl")
        .args(["list-units", "--state=failed", "--plain", "--no-legend"])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| unit_names(&String::from_utf8_lossy(&output.stdout)))
}

fn unit_names(list: &str) -> String {
    let mut kept = String::new();
    for unit in list
        .lines()
        .filter_map(|line| line.split_whitespace().next())
    {
        let unit = unit.strip_suffix(".service").unwrap_or(unit);
        // A name must survive `clean`: what it would refuse is replaced.
        let name: String = unit
            .chars()
            .map(|c| match c {
                c if c.is_ascii_alphanumeric() || "._-".contains(c) => c,
                _ => '_',
            })
            .take(MAX_VALUE)
            .collect();
        if !kept.is_empty() && kept.len() + name.len() + 1 > MAX_VALUE {
            break;
        }
        if !kept.is_empty() {
            kept.push('+');
        }
        kept.push_str(&name);
    }
    if kept.is_empty() {
        "none".to_string()
    } else {
        kept
    }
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
        failed_units(),
        reboot(Path::new("/run")),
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
    fn crashed_units_are_named_and_fit_the_field() {
        assert_eq!(unit_names(""), "none");
        let list = "postgresql.service loaded failed failed DB\nshop@1.service loaded failed\n";
        assert_eq!(unit_names(list), "postgresql+shop_1");
        let many = "a-rather-long-unit-name.service x\n".repeat(9);
        let names = unit_names(&many);
        assert!(names.len() <= MAX_VALUE, "{names}");
        let line = format!("failed_units={names}\n");
        assert_eq!(clean(&line), line);
    }

    #[test]
    fn a_booted_kernel_that_is_no_longer_current_asks_for_a_reboot() {
        let run = std::env::temp_dir().join(format!("nidril-reboot-{}", std::process::id()));
        for system in ["old", "new", "rebuilt"] {
            fs::create_dir_all(run.join(system)).unwrap();
        }
        for (system, kernel) in [("old", "6.1"), ("new", "6.2"), ("rebuilt", "6.1")] {
            fs::write(run.join(kernel), "").unwrap();
            std::os::unix::fs::symlink(run.join(kernel), run.join(system).join("kernel")).unwrap();
        }
        let current = |system: &str| {
            let _ = fs::remove_file(run.join("current-system"));
            std::os::unix::fs::symlink(run.join(system), run.join("current-system")).unwrap();
            reboot(&run)
        };
        assert_eq!(reboot(&run), None);
        std::os::unix::fs::symlink(run.join("old"), run.join("booted-system")).unwrap();
        assert_eq!(current("old").as_deref(), Some("no"));
        assert_eq!(current("rebuilt").as_deref(), Some("no"));
        assert_eq!(current("new").as_deref(), Some("required"));
        assert_eq!(clean("reboot=required\n"), "reboot=required\n");
        fs::remove_dir_all(&run).unwrap();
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
