use nidril_store::Store;
use std::{fs, sync::Barrier, thread};

#[test]
fn many_openers_of_a_new_database_all_succeed() {
    let dir = std::env::temp_dir().join(format!("nidril-open-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for round in 0..50 {
        let path = dir.join(format!("{round}.db"));
        let start = Barrier::new(8);
        thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    start.wait();
                    Store::open(&path)
                        .map(drop)
                        .map_err(|e| e.to_string())
                        .unwrap();
                });
            }
        });
    }
    fs::remove_dir_all(dir).unwrap();
}
