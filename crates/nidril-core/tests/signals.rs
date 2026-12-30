use nidril_core::signals::{trace, verify_restore, Outbox, Restored};

#[test]
fn a_dead_exporter_never_blocks_and_lost_lines_are_said() {
    let mut outbox = Outbox::new(2);
    for line in ["a", "b", "c"] {
        outbox.push(line);
    }
    assert_eq!(outbox.read(), ["[1 lines lost]", "b", "c"]);
}

#[test]
fn a_job_keeps_one_trace_id_end_to_end_and_no_canary() {
    let steps = trace(
        "t-1",
        &[
            ("requested", "x"),
            ("running", "token canary-5"),
            ("done", "ok"),
        ],
        &["canary-5"],
    );
    assert!(steps.iter().all(|s| s.trace == "t-1"));
    assert_eq!(steps.len(), 3);
    assert!(steps.iter().all(|s| !s.detail.contains("canary")));
}

#[test]
fn a_restore_must_give_back_the_same_checksums_and_a_torn_dump_is_never_valid() {
    let sums = [
        ("db".to_string(), "1".to_string()),
        ("volume".into(), "2".into()),
    ]
    .into();
    let other = [("db".to_string(), "9".to_string())].into();
    assert_eq!(verify_restore(true, &sums, &sums), Restored::Valid);
    assert_eq!(verify_restore(true, &sums, &other), Restored::Differs);
    assert_eq!(verify_restore(false, &sums, &sums), Restored::Inconsistent);
}
