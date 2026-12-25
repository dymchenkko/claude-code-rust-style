//! Integration tests for `TaskGraph`.

use taskgraph::{TaskGraph, TaskId};

/// Asserts `order` contains every task once and respects every dependency.
fn assert_valid_order(graph: &TaskGraph, order: &[TaskId]) {
    assert_eq!(order.len(), graph.len());
    let position = |id: TaskId| order.iter().position(|&o| o == id).unwrap();
    for &id in order {
        for prereq in graph.prerequisites(id) {
            assert!(
                position(prereq) < position(id),
                "{prereq} must precede {id}"
            );
        }
    }
}

#[test]
fn new_graph_is_empty() {
    let graph = TaskGraph::new();
    assert!(graph.is_empty());
    assert!(graph.execution_order().is_empty());
}

#[test]
fn duplicate_names_create_distinct_tasks() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("build");
    let b = graph.add_task("build");
    assert_ne!(a, b);
    assert_eq!(graph.name(a), "build");
    assert_eq!(graph.name(b), "build");
    graph.add_dependency(b, a).unwrap();
    assert_eq!(graph.execution_order(), vec![a, b]);
}

#[test]
fn independent_tasks_run_in_insertion_order() {
    let mut graph = TaskGraph::new();
    let ids: Vec<_> = ["c", "a", "b"]
        .into_iter()
        .map(|n| graph.add_task(n))
        .collect();
    assert_eq!(graph.execution_order(), ids);
}

#[test]
fn prerequisite_added_later_runs_first() {
    let mut graph = TaskGraph::new();
    let link = graph.add_task("link");
    let compile = graph.add_task("compile");
    graph.add_dependency(link, compile).unwrap();
    assert_eq!(graph.execution_order(), vec![compile, link]);
}

#[test]
fn ready_ties_break_by_insertion_order() {
    // A newly-ready earlier task overtakes a later task already waiting.
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    let d = graph.add_task("d");
    graph.add_dependency(a, b).unwrap();
    // Ready: b, c, d -> b first, then a becomes ready and beats c and d.
    assert_eq!(graph.execution_order(), vec![b, a, c, d]);
}

#[test]
fn diamond_order_is_valid_and_deterministic() {
    let mut graph = TaskGraph::new();
    let top = graph.add_task("top");
    let left = graph.add_task("left");
    let right = graph.add_task("right");
    let base = graph.add_task("base");
    graph.add_dependency(top, left).unwrap();
    graph.add_dependency(top, right).unwrap();
    graph.add_dependency(left, base).unwrap();
    graph.add_dependency(right, base).unwrap();

    let order = graph.execution_order();
    assert_valid_order(&graph, &order);
    assert_eq!(order, vec![base, left, right, top]);
}

#[test]
fn self_dependency_is_rejected() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let err = graph.add_dependency(a, a).unwrap_err();
    assert!(err.is_self_dependency());
    assert_eq!((err.task(), err.prerequisite()), (a, a));
    assert!(graph.prerequisites(a).is_empty());
    assert!(graph.dependents(a).is_empty());
}

#[test]
fn direct_cycle_is_rejected() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    graph.add_dependency(a, b).unwrap();
    let err = graph.add_dependency(b, a).unwrap_err();
    assert!(!err.is_self_dependency());
    assert_eq!((err.task(), err.prerequisite()), (b, a));
}

#[test]
fn transitive_cycle_is_rejected_and_graph_unchanged() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    graph.add_dependency(a, b).unwrap();
    graph.add_dependency(b, c).unwrap();

    let before = graph.execution_order();
    graph.add_dependency(c, a).unwrap_err();

    assert_eq!(graph.execution_order(), before);
    assert!(graph.prerequisites(c).is_empty());
    assert!(graph.dependents(a).is_empty());
}

#[test]
fn non_cyclic_dependency_across_branches_is_allowed() {
    // a -> b, c -> b; adding a -> c is fine (no path from c back to a).
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    graph.add_dependency(a, b).unwrap();
    graph.add_dependency(c, b).unwrap();
    graph.add_dependency(a, c).unwrap();
    assert_eq!(graph.execution_order(), vec![b, c, a]);
}

#[test]
fn dependents_follow_dependency_insertion_order() {
    let mut graph = TaskGraph::new();
    let base = graph.add_task("base");
    let x = graph.add_task("x");
    let y = graph.add_task("y");
    let z = graph.add_task("z");
    graph.add_dependency(z, base).unwrap();
    graph.add_dependency(x, base).unwrap();
    graph.add_dependency(y, base).unwrap();
    assert_eq!(graph.dependents(base), vec![z, x, y]);
    assert!(graph.dependents(x).is_empty());
}

#[test]
fn prerequisites_and_dependents_are_mirror_images() {
    let mut graph = TaskGraph::new();
    let ids: Vec<_> = (0..5).map(|i| graph.add_task(format!("t{i}"))).collect();
    for (task, prereq) in [(1, 0), (2, 0), (3, 1), (3, 2), (4, 3)] {
        graph.add_dependency(ids[task], ids[prereq]).unwrap();
    }
    for &id in &ids {
        for prereq in graph.prerequisites(id) {
            assert!(graph.dependents(prereq).contains(&id));
        }
        for dependent in graph.dependents(id) {
            assert!(graph.prerequisites(dependent).contains(&id));
        }
    }
    assert_eq!(graph.prerequisites(ids[3]), vec![ids[1], ids[2]]);
}

#[test]
fn duplicate_dependency_is_recorded_once() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    graph.add_dependency(a, b).unwrap();
    graph.add_dependency(a, b).unwrap();
    assert_eq!(graph.prerequisites(a), vec![b]);
    assert_eq!(graph.dependents(b), vec![a]);
}

#[test]
fn cycle_error_message_names_tasks() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    graph.add_dependency(a, b).unwrap();
    let message = graph.add_dependency(b, a).unwrap_err().to_string();
    assert!(message.contains(&b.to_string()) && message.contains(&a.to_string()));
    assert!(message.contains("cycle"));
}

#[test]
#[should_panic(expected = "does not belong to this graph")]
fn foreign_id_panics() {
    let mut other = TaskGraph::new();
    other.add_task("x");
    let foreign = other.add_task("y");
    let graph = TaskGraph::new();
    let _ = graph.name(foreign);
}
