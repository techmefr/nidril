use nidril_core::audit::{outcome, tail, Log, Outcome};

#[test]
fn the_log_only_grows_interrupted_work_is_unknown_and_cuts_are_said() {
    let mut log = Log::default();
    log.append("ana deployed blog");
    log.append("bo asked to erase it: refused");
    assert_eq!(log.entries().len(), 2);
    assert_eq!(outcome(false), Outcome::Unknown);
    assert_eq!(outcome(true), Outcome::Done);
    let lines: Vec<String> = ["1", "2", "3"].iter().map(|s| s.to_string()).collect();
    assert_eq!(tail(&lines, 2), ["[1 earlier lines not kept]", "2", "3"]);
    assert_eq!(tail(&lines, 3), lines);
}
