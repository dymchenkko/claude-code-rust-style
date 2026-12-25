//! Integration tests for `TaskGraph`.

use taskgraph::{TaskGraph, TaskId};

/// Asserts that every task in `order` appears after all of its prerequisites.
fn assert_topological(graph: &TaskGraph, order: &[TaskId]) {
    assert_eq!(order.len(), graph.len(), "every task appears exactly once");
    let pos = |id: TaskId| order.iter().position(|&x| x == id).unwrap();
    for id in graph.ids() {
        for pre in graph.prerequisites(id) {
            assert!(pos(pre) < pos(id), "{pre} must precede {id}");
        }
    }
}

#[test]
fn empty_graph_has_empty_order() {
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
    let ids: Vec<_> = ["c", "a", "b"]
        .into_iter()
        .map(|n| graph.add_task(n))
        .collect();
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
    assert_eq!(graph.execution_order(), [compile, link, test]);
}

#[test]
fn ties_are_broken_by_insertion_order_as_tasks_become_ready() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    let d = graph.add_task("d");
    // `a` waits on `d`; `b` and `c` are ready immediately.
    graph.add_dependency(a, d).unwrap();
    // Ready: b, c, d -> b, c, d in order; `d` then unlocks `a`.
    assert_eq!(graph.execution_order(), [b, c, d, a]);

    // A task unlocked mid-way jumps ahead of later-added ready tasks.
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    graph.add_dependency(a, b).unwrap();
    // Ready: b, c -> b. Now a and c ready -> a before c.
    assert_eq!(graph.execution_order(), [b, a, c]);
}

#[test]
fn diamond_is_ordered() {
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
    assert_eq!(order, [bottom, left, right, top]);
    assert_topological(&graph, &order);
}

#[test]
fn self_dependency_is_rejected() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let err = graph.add_dependency(a, a).unwrap_err();
    assert_eq!(err.task(), a);
    assert_eq!(err.prerequisite(), a);
    assert!(err.to_string().contains("itself"));
    assert!(graph.prerequisites(a).is_empty());
    assert!(graph.dependents(a).is_empty());
}

#[test]
fn direct_cycle_is_rejected_and_graph_unchanged() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    graph.add_dependency(a, b).unwrap();
    let err = graph.add_dependency(b, a).unwrap_err();
    assert_eq!((err.task(), err.prerequisite()), (b, a));
    assert!(err.to_string().contains("cycle"));
    assert!(graph.prerequisites(b).is_empty());
    assert_eq!(graph.dependents(a), Vec::<TaskId>::new());
    assert_eq!(graph.execution_order(), [b, a]);
}

#[test]
fn transitive_cycle_is_rejected() {
    let mut graph = TaskGraph::new();
    let ids: Vec<_> = (0..5).map(|i| graph.add_task(format!("t{i}"))).collect();
    for w in ids.windows(2) {
        graph.add_dependency(w[1], w[0]).unwrap();
    }
    assert!(graph.add_dependency(ids[0], ids[4]).is_err());
    assert!(graph.add_dependency(ids[1], ids[3]).is_err());
    // The reverse direction (a redundant shortcut) is fine.
    graph.add_dependency(ids[4], ids[0]).unwrap();
    assert_eq!(graph.execution_order(), ids);
}

#[test]
fn dependents_and_prerequisites_follow_insertion_order() {
    let mut graph = TaskGraph::new();
    let base = graph.add_task("base");
    let x = graph.add_task("x");
    let y = graph.add_task("y");
    let z = graph.add_task("z");
    graph.add_dependency(z, base).unwrap();
    graph.add_dependency(x, base).unwrap();
    graph.add_dependency(y, base).unwrap();
    assert_eq!(graph.dependents(base), [z, x, y]);

    graph.add_dependency(z, y).unwrap();
    graph.add_dependency(z, x).unwrap();
    assert_eq!(graph.prerequisites(z), [base, y, x]);
    assert_eq!(graph.dependents(z), Vec::<TaskId>::new());
}

#[test]
fn duplicate_dependency_is_recorded_once() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    graph.add_dependency(a, b).unwrap();
    graph.add_dependency(a, b).unwrap();
    assert_eq!(graph.dependents(b), [a]);
    assert_eq!(graph.prerequisites(a), [b]);
    assert_eq!(graph.execution_order(), [b, a]);
}

#[test]
fn walking_both_directions_is_consistent() {
    let mut graph = TaskGraph::new();
    let ids: Vec<_> = (0..8).map(|i| graph.add_task(format!("t{i}"))).collect();
    // A deterministic pseudo-random set of forward edges (always acyclic).
    for i in 0..ids.len() {
        for j in 0..i {
            if (i * 7 + j * 3) % 4 == 0 {
                graph.add_dependency(ids[i], ids[j]).unwrap();
            }
        }
    }
    for &id in &ids {
        for pre in graph.prerequisites(id) {
            assert!(graph.dependents(pre).contains(&id));
        }
        for dep in graph.dependents(id) {
            assert!(graph.prerequisites(dep).contains(&id));
        }
    }
    assert_topological(&graph, &graph.execution_order());
}

#[test]
#[should_panic(expected = "does not belong to this graph")]
fn foreign_handle_panics() {
    let mut other = TaskGraph::new();
    other.add_task("a");
    let foreign = other.add_task("b");
    let graph = TaskGraph::new();
    let _ = graph.name(foreign);
}
