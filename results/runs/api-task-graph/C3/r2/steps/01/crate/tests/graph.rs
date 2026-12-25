//! Integration tests for `TaskGraph`.

use std::collections::HashSet;

use taskgraph::{TaskGraph, TaskId};

/// Asserts that `order` contains every task exactly once and respects every edge.
fn assert_valid_order(graph: &TaskGraph, order: &[TaskId]) {
    assert_eq!(order.len(), graph.len());
    let unique: HashSet<_> = order.iter().collect();
    assert_eq!(unique.len(), graph.len());
    let position = |id: TaskId| order.iter().position(|&o| o == id).unwrap();
    for id in graph.ids() {
        for pre in graph.prerequisites(id) {
            assert!(position(pre) < position(id), "{pre} must precede {id}");
        }
    }
}

fn names(graph: &TaskGraph, ids: &[TaskId]) -> Vec<String> {
    ids.iter().map(|&id| graph.name(id).to_owned()).collect()
}

#[test]
fn empty_graph_has_empty_order() {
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
    assert_eq!(graph.len(), 2);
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
fn prerequisites_come_first() {
    let mut graph = TaskGraph::new();
    let link = graph.add_task("link");
    let compile = graph.add_task("compile");
    let fetch = graph.add_task("fetch");
    graph.add_dependency(link, compile).unwrap();
    graph.add_dependency(compile, fetch).unwrap();

    let order = graph.execution_order();
    assert_eq!(names(&graph, &order), ["fetch", "compile", "link"]);
}

#[test]
fn ready_ties_break_by_insertion_order() {
    // d depends on a; b and c are free. After "a" runs, both b, c and d are
    // ready, and must come out in insertion order.
    let mut graph = TaskGraph::new();
    let d = graph.add_task("d");
    let b = graph.add_task("b");
    let a = graph.add_task("a");
    let c = graph.add_task("c");
    graph.add_dependency(d, a).unwrap();
    graph.add_dependency(b, a).unwrap();

    // Initially ready: a, c (d and b wait on a). a was added before c.
    // After a: d, b, c ready -> d (0), b (1), c (3).
    assert_eq!(graph.execution_order(), [a, d, b, c]);
}

#[test]
fn newly_ready_task_preempts_later_added_ready_task() {
    let mut graph = TaskGraph::new();
    let first = graph.add_task("first");
    let second = graph.add_task("second");
    let late = graph.add_task("late");
    graph.add_dependency(second, first).unwrap();
    // `late` is ready from the start but `second` was added earlier, so once
    // `first` finishes, `second` wins.
    assert_eq!(graph.execution_order(), [first, second, late]);
}

#[test]
fn diamond_order_is_valid() {
    let mut graph = TaskGraph::new();
    let top = graph.add_task("top");
    let left = graph.add_task("left");
    let right = graph.add_task("right");
    let bottom = graph.add_task("bottom");
    graph.add_dependency(top, left).unwrap();
    graph.add_dependency(top, right).unwrap();
    graph.add_dependency(left, bottom).unwrap();
    graph.add_dependency(right, bottom).unwrap();

    let order = graph.execution_order();
    assert_valid_order(&graph, &order);
    assert_eq!(order, [bottom, left, right, top]);
}

#[test]
fn dependents_and_prerequisites_walk_both_directions() {
    let mut graph = TaskGraph::new();
    let lib = graph.add_task("lib");
    let app = graph.add_task("app");
    let tests = graph.add_task("tests");
    let docs = graph.add_task("docs");
    graph.add_dependency(tests, lib).unwrap();
    graph.add_dependency(app, lib).unwrap();
    graph.add_dependency(docs, lib).unwrap();
    graph.add_dependency(docs, app).unwrap();

    // Order follows when each dependency was added, not task insertion order.
    assert_eq!(graph.dependents(lib), [tests, app, docs]);
    assert_eq!(graph.dependents(app), [docs]);
    assert!(graph.dependents(docs).is_empty());

    assert_eq!(graph.prerequisites(docs), [lib, app]);
    assert!(graph.prerequisites(lib).is_empty());

    // Every edge is visible from both ends.
    for id in graph.ids() {
        for pre in graph.prerequisites(id) {
            assert!(graph.dependents(pre).contains(&id));
        }
        for dep in graph.dependents(id) {
            assert!(graph.prerequisites(dep).contains(&id));
        }
    }
}

#[test]
fn repeated_dependency_is_recorded_once() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    graph.add_dependency(a, b).unwrap();
    graph.add_dependency(a, b).unwrap();
    assert_eq!(graph.prerequisites(a), [b]);
    assert_eq!(graph.dependents(b), [a]);
    assert_eq!(graph.execution_order(), [b, a]);
}

#[test]
fn self_dependency_is_rejected() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let err = graph.add_dependency(a, a).unwrap_err();
    assert_eq!(err.task(), a);
    assert_eq!(err.prerequisite(), a);
    assert_eq!(err.cycle(), [a, a]);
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
    assert_eq!(err.cycle(), [b, a, b]);
}

#[test]
fn transitive_cycle_is_rejected_and_graph_unchanged() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    let d = graph.add_task("d");
    graph.add_dependency(a, b).unwrap();
    graph.add_dependency(b, c).unwrap();
    graph.add_dependency(c, d).unwrap();

    let before: Vec<_> = graph
        .ids()
        .map(|id| (graph.prerequisites(id), graph.dependents(id)))
        .collect();
    let order_before = graph.execution_order();

    let err = graph.add_dependency(d, a).unwrap_err();
    assert_eq!(err.task(), d);
    assert_eq!(err.prerequisite(), a);
    assert_eq!(err.cycle(), [d, a, b, c, d]);

    let after: Vec<_> = graph
        .ids()
        .map(|id| (graph.prerequisites(id), graph.dependents(id)))
        .collect();
    assert_eq!(before, after);
    assert_eq!(graph.execution_order(), order_before);

    // The graph is still usable afterwards.
    let extra = graph.add_task("e");
    graph.add_dependency(extra, a).unwrap();
    assert_valid_order(&graph, &graph.execution_order());
}

#[test]
fn reverse_edge_without_cycle_is_allowed() {
    // a -> b and c -> b; adding b -> c would cycle, but a -> c does not.
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    graph.add_dependency(a, b).unwrap();
    graph.add_dependency(c, b).unwrap();
    graph.add_dependency(a, c).unwrap();
    assert!(graph.add_dependency(b, c).is_err());
    assert_eq!(graph.execution_order(), [b, c, a]);
}

#[test]
fn cycle_error_display_names_the_cycle() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    graph.add_dependency(a, b).unwrap();
    let err = graph.add_dependency(b, a).unwrap_err();
    let message = err.to_string();
    assert!(message.contains(&format!("{b} -> {a} -> {b}")), "{message}");
}

#[test]
fn larger_graph_produces_valid_order() {
    // Deterministic pseudo-random DAG: edges only point from higher to lower
    // index, so every one of them must be accepted.
    let mut graph = TaskGraph::new();
    let ids: Vec<_> = (0..200).map(|i| graph.add_task(format!("t{i}"))).collect();
    let mut state: u32 = 12345;
    for i in 1..ids.len() {
        for _ in 0..3 {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let j = (state >> 8) as usize % i;
            graph.add_dependency(ids[i], ids[j]).unwrap();
        }
    }
    // Reversing any existing edge must be rejected.
    for &id in &ids {
        for pre in graph.prerequisites(id) {
            assert!(graph.add_dependency(pre, id).is_err());
        }
    }
    assert_valid_order(&graph, &graph.execution_order());
}

#[test]
#[should_panic(expected = "does not belong to this graph")]
fn foreign_handle_panics() {
    let mut other = TaskGraph::new();
    other.add_task("x");
    let foreign = other.add_task("y");
    let mut graph = TaskGraph::new();
    graph.add_task("only");
    let _ = graph.name(foreign);
}

#[test]
fn graph_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<TaskGraph>();
    assert_send_sync::<taskgraph::CycleError>();
}
