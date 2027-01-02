use nidril_exec::{Action, Executor};
use std::fs;

#[test]
fn only_a_named_script_and_plain_values_are_understood() {
    for text in [
        "scripts",
        "script run clean-store",
        "script run clean-store days=30",
        "script run export month=2026-12 path=/srv/out/a+b",
        "script stop clean-store",
        "script suspend clean-store",
        "script resume clean-store",
    ] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in [
        "script",
        "script run",
        "script run ../etc",
        "script run Clean",
        "script run clean days",
        "script run clean days=",
        "script run clean =30",
        "script run clean Days=30",
        "script run clean days=$(id)",
        "script run clean days=1;id",
        "script run clean days='1'",
        "script stop clean now=1",
        "script edit clean",
        "scripts all",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text:?}");
    }
    let many: Vec<String> = (0..13).map(|n| format!("v{n}=1")).collect();
    let many = format!("script run clean {}", many.join(" "));
    assert!(many.parse::<Action>().is_err());
}

#[test]
fn a_host_without_scripts_runs_none() {
    let host = Executor::new([]).unwrap();
    for text in ["scripts", "script run clean-store"] {
        assert!(host.execute(&text.parse().unwrap()).is_err(), "{text}");
    }
    let can = host.execute(&"capabilities".parse().unwrap()).unwrap();
    assert!(!can.contains("script"), "{can}");

    let dir = std::env::temp_dir().join(format!("nidril-scripts-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("status"), "at=1\ncount=0\n").unwrap();
    let host = Executor::new([]).unwrap().with_scripts(dir.clone());
    let told = host.execute(&"scripts".parse().unwrap()).unwrap();
    assert!(told.contains("count=0"), "{told}");
    let can = host.execute(&"capabilities".parse().unwrap()).unwrap();
    assert!(can.contains("\nscripts=on"), "{can}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_one_thing_sent_is_sent_again() {
    for text in ["events", "resend 0123456789ab"] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in [
        "events all",
        "resend",
        "resend all",
        "resend 0123456789aG",
        "resend ../../../../a",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text:?}");
    }
}

#[test]
fn a_relay_is_tried_for_one_plain_address() {
    for text in [
        "mail relay me@example.org",
        "mail relay a.b+c@mail.example.org",
    ] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in [
        "mail relay",
        "mail relay me",
        "mail relay @example.org",
        "mail relay me@host",
        "mail relay a@b@example.org",
        "mail relay <me@example.org>",
        "mail host@mail me@example.org",
        "mail relay me@example.org you@example.org",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text}");
    }
}

#[test]
fn a_silence_has_an_end_or_hours_and_a_reason() {
    for text in [
        "silences",
        "silence shop 4h moving the database",
        "silence host 168h été, à l'atelier",
        "silence shop mon,fri 22:00-02:30 Europe/Paris nightly work",
        "silence shop sun 02:00-04:00 UTC backup",
        "unsilence shop",
    ] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
    }
    for text in [
        "silence shop",
        "silence shop 4h",
        "silence shop 0h why",
        "silence shop 04h why",
        "silence shop 169h why",
        "silence shop 4h $(id)",
        "silence shop 4h  ",
        "silence shop mon 02:00-04:00 UTC",
        "silence shop fri,mon 02:00-04:00 UTC why",
        "silence shop mon,mon 02:00-04:00 UTC why",
        "silence shop mon 02:00-02:00 UTC why",
        "silence shop mon 24:00-02:00 UTC why",
        "silence shop mon 2:00-04:00 UTC why",
        "silence shop mon 02:00-04:00 ../etc why",
        "silence Shop 4h why",
        "unsilence shop now",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text}");
    }
}

#[test]
fn a_space_for_files_is_given_to_one_group() {
    assert_eq!(
        "files photos".parse::<Action>().unwrap().to_string(),
        "files photos"
    );
    for text in [
        "files",
        "files photos 5",
        "files ../photos",
        "files host@mail",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text}");
    }
}
