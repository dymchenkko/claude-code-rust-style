//! Integration tests for `TaskGraph`.

use taskgraph::{TaskGraph, TaskId};

/// Asserts that `order` contains every task once and respects all dependencies.
fn assert_valid_order(graph: &TaskGraph, order: &[TaskId]) {
    assert_eq!(order.len(), graph.len());
    let pos = |id: TaskId| order.iter().position(|&x| x == id).expect("task missing");
    for id in graph.ids() {
        for prereq in graph.prerequisites(id) {
            assert!(pos(prereq) < pos(id), "{prereq} must come before {id}");
        }
    }
}

#[test]
fn empty_graph() {
    let graph = TaskGraph::new();
    assert!(graph.is_empty());
    assert!(graph.execution_order().is_empty());
}

#[test]
fn names_need_not_be_unique() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("build");
    let b = graph.add_task(String::from("build"));
    assert_ne!(a, b);
    assert_eq!(graph.name(a), "build");
    assert_eq!(graph.name(b), "build");
}

#[test]
fn independent_tasks_keep_insertion_order() {
    let mut graph = TaskGraph::new();
    let ids: Vec<_> = (0..5).map(|i| graph.add_task(format!("t{i}"))).collect();
    assert_eq!(graph.execution_order(), ids);
}

#[test]
fn prerequisites_come_first() {
    let mut graph = TaskGraph::new();
    let test = graph.add_task("test");
    let link = graph.add_task("link");
    let compile = graph.add_task("compile");
    graph.add_dependency(test, link).unwrap();
    graph.add_dependency(link, compile).unwrap();
    assert_eq!(graph.execution_order(), vec![compile, link, test]);
}

#[test]
fn ties_broken_by_insertion_order_among_ready_tasks() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    let d = graph.add_task("d");
    // a depends on d; b and c are free. Ready at start: b, c, d.
    // After d runs, a becomes ready and is earliest-added among ready tasks.
    graph.add_dependency(a, d).unwrap();
    assert_eq!(graph.execution_order(), vec![b, c, d, a]);

    // A task that becomes ready later still precedes later-added ready tasks.
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    graph.add_dependency(a, b).unwrap();
    // Ready at start: b, c. b runs, a becomes ready and precedes c.
    assert_eq!(graph.execution_order(), vec![b, a, c]);
}

#[test]
fn diamond() {
    let mut graph = TaskGraph::new();
    let top = graph.add_task("top");
    let left = graph.add_task("left");
    let right = graph.add_task("right");
    let bottom = graph.add_task("bottom");
    graph.add_dependency(left, top).unwrap();
    graph.add_dependency(right, top).unwrap();
    graph.add_dependency(bottom, left).unwrap();
    graph.add_dependency(bottom, right).unwrap();
    let order = graph.execution_order();
    assert_eq!(order, vec![top, left, right, bottom]);
    assert_valid_order(&graph, &order);
}

#[test]
fn walks_both_directions_in_insertion_order() {
    let mut graph = TaskGraph::new();
    let lib = graph.add_task("lib");
    let x = graph.add_task("x");
    let y = graph.add_task("y");
    let z = graph.add_task("z");
    graph.add_dependency(z, lib).unwrap();
    graph.add_dependency(x, lib).unwrap();
    graph.add_dependency(y, lib).unwrap();
    graph.add_dependency(z, x).unwrap();

    assert_eq!(graph.dependents(lib), vec![z, x, y]);
    assert_eq!(graph.dependents(x), vec![z]);
    assert!(graph.dependents(z).is_empty());
    assert_eq!(graph.prerequisites(z), vec![lib, x]);
    assert!(graph.prerequisites(lib).is_empty());
}

#[test]
fn duplicate_dependency_is_idempotent() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    graph.add_dependency(a, b).unwrap();
    graph.add_dependency(a, b).unwrap();
    assert_eq!(graph.dependents(b), vec![a]);
    assert_eq!(graph.prerequisites(a), vec![b]);
}

#[test]
fn self_dependency_rejected() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let err = graph.add_dependency(a, a).unwrap_err();
    assert_eq!(err.task(), a);
    assert_eq!(err.prerequisite(), a);
    assert!(err.to_string().contains("itself"));
    assert!(graph.dependents(a).is_empty());
    assert!(graph.prerequisites(a).is_empty());
}

#[test]
fn direct_cycle_rejected_and_graph_unchanged() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    graph.add_dependency(a, b).unwrap();
    let err = graph.add_dependency(b, a).unwrap_err();
    assert_eq!((err.task(), err.prerequisite()), (b, a));
    assert_eq!(graph.dependents(a), Vec::<TaskId>::new());
    assert_eq!(graph.prerequisites(b), Vec::<TaskId>::new());
    assert_eq!(graph.execution_order(), vec![b, a]);
}

#[test]
fn transitive_cycle_rejected_and_graph_unchanged() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    graph.add_dependency(b, a).unwrap();
    graph.add_dependency(c, b).unwrap();
    assert!(graph.add_dependency(a, c).is_err());
    assert!(graph.prerequisites(a).is_empty());
    assert!(graph.dependents(c).is_empty());
    assert_eq!(graph.execution_order(), vec![a, b, c]);
    // The graph still accepts valid dependencies afterwards.
    let d = graph.add_task("d");
    graph.add_dependency(a, d).unwrap();
    assert_eq!(graph.execution_order(), vec![d, a, b, c]);
}

#[test]
fn error_is_std_error() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let err: Box<dyn std::error::Error + Send + Sync> =
        Box::new(graph.add_dependency(a, a).unwrap_err());
    assert!(!err.to_string().is_empty());
}

#[test]
fn long_chain_does_not_overflow() {
    let mut graph = TaskGraph::new();
    let ids: Vec<_> = (0..10_000)
        .map(|i| graph.add_task(format!("t{i}")))
        .collect();
    for pair in ids.windows(2) {
        graph.add_dependency(pair[0], pair[1]).unwrap();
    }
    assert!(graph.add_dependency(ids[9_999], ids[0]).is_err());
    let order = graph.execution_order();
    let expected: Vec<_> = ids.iter().rev().copied().collect();
    assert_eq!(order, expected);
}

#[test]
#[should_panic(expected = "does not belong")]
fn foreign_id_panics() {
    let mut other = TaskGraph::new();
    other.add_task("x");
    let foreign = other.add_task("y");
    let graph = TaskGraph::new();
    let _ = graph.name(foreign);
}

#[test]
fn graph_is_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<TaskGraph>();
    check::<TaskId>();
    check::<taskgraph::CycleError>();
}
