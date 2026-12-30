use nidril_core::graph::{Graph, GraphError};

const NOTHING: [&str; 0] = [];

fn blog() -> Graph {
    let mut graph = Graph::default();
    graph.declare("site", ["cms"]).unwrap();
    graph.declare("cms", ["database"]).unwrap();
    graph.declare("database", NOTHING).unwrap();
    graph
}

#[test]
fn services_start_after_what_they_need() {
    assert_eq!(blog().start_order().unwrap(), ["database", "cms", "site"]);
}

#[test]
fn a_cycle_is_reported_with_its_path() {
    let mut graph = Graph::default();
    graph.declare("a", ["b"]).unwrap();
    graph.declare("b", ["c"]).unwrap();
    graph.declare("c", ["a"]).unwrap();
    let path = ["a", "b", "c", "a"].map(String::from).to_vec();
    assert_eq!(graph.start_order(), Err(GraphError::Cycle(path)));
}

#[test]
fn a_service_cannot_need_itself_or_something_undeclared() {
    let mut graph = Graph::default();
    graph.declare("a", ["a"]).unwrap();
    assert!(matches!(graph.start_order(), Err(GraphError::Cycle(_))));

    let mut graph = Graph::default();
    graph.declare("a", ["missing"]).unwrap();
    assert_eq!(
        graph.start_order(),
        Err(GraphError::Unknown("missing".into()))
    );
}

#[test]
fn a_service_is_declared_once() {
    let mut graph = blog();
    assert_eq!(
        graph.declare("cms", NOTHING),
        Err(GraphError::Duplicate("cms".into()))
    );
}

#[test]
fn archiving_a_needed_service_is_refused() {
    let mut graph = blog();
    let refusal = graph.archive("database").unwrap_err();
    assert_eq!(
        refusal,
        GraphError::InUse {
            service: "database".into(),
            by: vec!["cms".into()],
        }
    );
    assert_eq!(graph.start_order().unwrap().len(), 3);
    graph.archive("site").unwrap();
    graph.archive("cms").unwrap();
    graph.archive("database").unwrap();
    assert!(graph.start_order().unwrap().is_empty());
}
