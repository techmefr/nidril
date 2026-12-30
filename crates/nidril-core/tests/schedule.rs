use nidril_core::schedule::Daily;

const DAY: u64 = 86_400;
const HOUR: u64 = 3600;

#[test]
fn a_restart_after_the_window_does_not_run_twice() {
    let mut daily = Daily::default();
    assert!(!daily.due(10 * DAY + HOUR, 0, 2 * HOUR));
    assert!(daily.due(10 * DAY + 2 * HOUR, 0, 2 * HOUR));
    let mut restarted = Daily {
        done: daily.done.clone(),
    };
    assert!(!restarted.due(10 * DAY + 5 * HOUR, 0, 2 * HOUR));
    assert!(restarted.due(11 * DAY + 2 * HOUR, 0, 2 * HOUR));
}

/// Summer time: from UTC+1 to UTC+2 the local 02:30 does not exist, and on the
/// way back it happens twice.
#[test]
fn the_clock_change_runs_once_in_spring_and_in_autumn() {
    let at = 2 * HOUR + HOUR / 2;
    let summer = 2 * HOUR as i64;
    let winter = HOUR as i64;
    let mut spring = Daily::default();
    let change = 100 * DAY + HOUR;
    let ran = [
        spring.due(change - 60, winter, at),
        spring.due(change, summer, at),
        spring.due(change + HOUR, summer, at),
    ];
    assert_eq!(ran, [false, true, false]);
    let mut autumn = Daily::default();
    let back = 200 * DAY + HOUR;
    let ran = [
        autumn.due(back - HOUR / 2, summer, at),
        autumn.due(back + HOUR / 2, winter, at),
    ];
    assert_eq!(ran, [true, false]);
}
