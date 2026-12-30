use nidril_core::scaling::{Policy, Scaler};

const POLICY: Policy = Policy {
    min: 1,
    max: 3,
    high: 80,
    low: 20,
    cooldown: 60,
};

#[test]
fn an_oscillating_load_does_not_flap_and_the_quota_holds() {
    let mut scaler = Scaler::starting_with(1);
    let mut changes = 0;
    let mut before = 1;
    for second in 0..120 {
        let load = if second % 2 == 0 { 100 } else { 0 };
        let now = scaler.observe(POLICY, load, second);
        changes += u32::from(now != before);
        before = now;
    }
    assert!(changes <= 2, "{changes} changes in two minutes");
    for minute in 3..20 {
        assert!(scaler.observe(POLICY, 100, minute * 60) <= 3);
    }
    assert_eq!(scaler.replicas, 3);
}
