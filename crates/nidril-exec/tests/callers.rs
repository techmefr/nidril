use nidril_exec::{bind, request, Action, Executor, RequestError};
use std::{os::unix::fs::MetadataExt, thread};

#[test]
fn only_the_declared_user_gets_an_answer() {
    let dir = std::env::temp_dir().join(format!("nidril-callers-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("blog")).unwrap();
    let me = std::fs::metadata(&dir).unwrap().uid();
    let start = |name: &str, user: u32| {
        let socket = dir.join(name);
        let listener = bind(&socket).unwrap();
        let executor = Executor::new([("blog".to_string(), dir.join("blog"))])
            .unwrap()
            .only_from(vec![user]);
        thread::spawn(move || executor.serve(listener));
        socket
    };
    let status: Action = "status blog".parse().unwrap();
    assert!(matches!(request(&start("mine", me), &status), Ok(Ok(_))));
    assert!(matches!(
        request(&start("other", me + 1), &status),
        Err(RequestError::InDoubt(_))
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}
