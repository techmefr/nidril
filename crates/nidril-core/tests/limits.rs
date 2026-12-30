use nidril_core::limits::{gpu_hosts, judge, Limit, Verdict};

const LIMIT: Limit = Limit {
    cpu_millis: 500,
    memory_mb: 256,
    gpus: 1,
};

#[test]
fn a_service_over_its_limit_is_isolated_and_a_missing_gpu_is_said() {
    assert_eq!(judge(LIMIT, 500, 256), Verdict::Within);
    assert_eq!(judge(LIMIT, 501, 10), Verdict::Isolate);
    assert_eq!(judge(LIMIT, 10, 257), Verdict::Isolate);
    assert_eq!(gpu_hosts(LIMIT, &[("a", 0), ("b", 2)]), Ok(vec!["b"]));
    assert_eq!(
        gpu_hosts(LIMIT, &[("a", 0)]),
        Err("no compatible host offers 1 GPU(s)".to_string())
    );
}
