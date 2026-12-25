use super::*;

fn names(graph: &TaskGraph, ids: &[TaskId]) -> Vec<String> {
    ids.iter().map(|&id| graph.name(id).to_owned()).collect()
}

/// Asserts every task appears exactly once and after all its prerequisites.
fn assert_valid_order(graph: &TaskGraph) {
    let order = graph.execution_order();
    assert_eq!(order.len(), graph.len());
    let position = |id: TaskId| {
        order
            .iter()
            .position(|&o| o == id)
            .expect("task missing from order")
    };
    for &task in &order {
        for prerequisite in graph.prerequisites(task) {
            assert!(position(prerequisite) < position(task));
        }
    }
}

#[test]
fn empty_graph() {
    let graph = TaskGraph::new();
    assert!(graph.is_empty());
    assert_eq!(graph.len(), 0);
    assert!(graph.execution_order().is_empty());
}

#[test]
fn names_need_not_be_unique() {
    let mut graph = TaskGraph::default();
    let a = graph.add_task("build");
    let b = graph.add_task(String::from("build"));
    assert_ne!(a, b);
    assert_eq!(graph.name(a), "build");
    assert_eq!(graph.name(b), "build");
    assert_eq!(graph.len(), 2);
}

#[test]
fn independent_tasks_run_in_insertion_order() {
    let mut graph = TaskGraph::new();
    let ids: Vec<_> = ["a", "b", "c", "d"].map(|n| graph.add_task(n)).into();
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
    assert_eq!(graph.execution_order(), vec![fetch, compile, link]);
}

#[test]
fn ready_ties_break_by_insertion_order() {
    // a0 and a1 are roots; c depends on a1 only; b depends on a0 only.
    // After a0 runs, b becomes ready; but a1 (added earlier than b) is
    // also ready and must come first. Then b (index 2) before c (index 3).
    let mut graph = TaskGraph::new();
    let a0 = graph.add_task("a0");
    let a1 = graph.add_task("a1");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    graph.add_dependency(b, a0).unwrap();
    graph.add_dependency(c, a1).unwrap();
    assert_eq!(graph.execution_order(), vec![a0, a1, b, c]);
}

#[test]
fn late_ready_task_does_not_jump_ahead_of_earlier_ready_task() {
    // `first` depends on `last`; `middle` is independent.
    // Ready initially: middle, last. `middle` (index 1) runs before `last`
    // (index 2), then `first` once `last` completes.
    let mut graph = TaskGraph::new();
    let first = graph.add_task("first");
    let middle = graph.add_task("middle");
    let last = graph.add_task("last");
    graph.add_dependency(first, last).unwrap();
    assert_eq!(graph.execution_order(), vec![middle, last, first]);
}

#[test]
fn newly_ready_task_with_lower_index_goes_first() {
    // Ready initially: b (1), c (2). Running b frees a (0), which must
    // then precede c since it was added earlier.
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    graph.add_dependency(a, b).unwrap();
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
    assert_eq!(graph.execution_order(), vec![top, left, right, bottom]);
    assert_valid_order(&graph);
}

#[test]
fn walks_both_directions() {
    let mut graph = TaskGraph::new();
    let lib = graph.add_task("lib");
    let bin = graph.add_task("bin");
    let test = graph.add_task("test");
    let docs = graph.add_task("docs");
    graph.add_dependency(test, lib).unwrap();
    graph.add_dependency(bin, lib).unwrap();
    graph.add_dependency(docs, lib).unwrap();
    graph.add_dependency(test, bin).unwrap();

    // Dependents follow the order the dependencies were added, not task order.
    assert_eq!(graph.dependents(lib), vec![test, bin, docs]);
    assert_eq!(graph.dependents(bin), vec![test]);
    assert!(graph.dependents(test).is_empty());

    assert_eq!(graph.prerequisites(test), vec![lib, bin]);
    assert_eq!(graph.prerequisites(bin), vec![lib]);
    assert!(graph.prerequisites(lib).is_empty());
}

#[test]
fn duplicate_dependency_is_a_noop() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    graph.add_dependency(b, a).unwrap();
    graph.add_dependency(b, a).unwrap();
    assert_eq!(graph.dependents(a), vec![b]);
    assert_eq!(graph.prerequisites(b), vec![a]);
}

#[test]
fn self_dependency_is_rejected() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let err = graph.add_dependency(a, a).unwrap_err();
    assert!(err.is_self_dependency());
    assert_eq!(err.task(), a);
    assert_eq!(err.prerequisite(), a);
    assert_eq!(err.to_string(), "task `a` cannot depend on itself");
    assert!(graph.dependents(a).is_empty());
    assert!(graph.prerequisites(a).is_empty());
}

#[test]
fn direct_cycle_is_rejected() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    graph.add_dependency(b, a).unwrap();
    let err = graph.add_dependency(a, b).unwrap_err();
    assert!(!err.is_self_dependency());
    assert_eq!(
        err.to_string(),
        "task `a` cannot depend on `b`: `b` already depends on `a`"
    );
}

#[test]
fn transitive_cycle_is_rejected_and_graph_unchanged() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    let d = graph.add_task("d");
    graph.add_dependency(b, a).unwrap();
    graph.add_dependency(c, b).unwrap();
    graph.add_dependency(d, c).unwrap();

    let before = (
        graph.execution_order(),
        [a, b, c, d].map(|t| graph.dependents(t)),
        [a, b, c, d].map(|t| graph.prerequisites(t)),
    );
    let err = graph.add_dependency(a, d).unwrap_err();
    assert_eq!((err.task(), err.prerequisite()), (a, d));
    let after = (
        graph.execution_order(),
        [a, b, c, d].map(|t| graph.dependents(t)),
        [a, b, c, d].map(|t| graph.prerequisites(t)),
    );
    assert_eq!(before, after);

    // The graph is still fully usable afterwards.
    graph.add_dependency(d, a).unwrap();
    assert_eq!(
        names(&graph, &graph.execution_order()),
        ["a", "b", "c", "d"]
    );
}

#[test]
fn reverse_edge_without_cycle_is_allowed() {
    // a -> b and a -> c; c depending on b is fine (no path from b to c).
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let c = graph.add_task("c");
    graph.add_dependency(b, a).unwrap();
    graph.add_dependency(c, a).unwrap();
    graph.add_dependency(c, b).unwrap();
    graph.add_dependency(b, c).unwrap_err();
    assert_eq!(graph.execution_order(), vec![a, b, c]);
}

#[test]
fn long_chain_does_not_overflow_stack() {
    let mut graph = TaskGraph::new();
    let ids: Vec<_> = (0..100_000)
        .map(|i| graph.add_task(i.to_string()))
        .collect();
    for pair in ids.windows(2) {
        graph.add_dependency(pair[0], pair[1]).unwrap();
    }
    let last = *ids.last().unwrap();
    assert!(graph.add_dependency(last, ids[0]).is_err());
    let order = graph.execution_order();
    assert_eq!(order.first(), Some(&last));
    assert_eq!(order.last(), Some(&ids[0]));
}

#[test]
fn pseudo_random_graph_order_is_valid() {
    // Small deterministic LCG so the test needs no dependencies.
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move |bound: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(state >> 33).unwrap() % bound
    };
    let mut graph = TaskGraph::new();
    let ids: Vec<_> = (0..200).map(|i| graph.add_task(format!("t{i}"))).collect();
    let mut rejected = 0;
    for _ in 0..1_000 {
        let (t, p) = (ids[next(ids.len())], ids[next(ids.len())]);
        if graph.add_dependency(t, p).is_err() {
            rejected += 1;
        }
    }
    assert!(rejected > 0, "test should exercise cycle rejection");
    assert_valid_order(&graph);
}

#[test]
fn clone_is_independent_and_shares_ids() {
    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let b = graph.add_task("b");
    let mut copy = graph.clone();
    copy.add_dependency(a, b).unwrap();
    assert!(graph.prerequisites(a).is_empty());
    assert_eq!(copy.prerequisites(a), vec![b]);
}

#[test]
#[should_panic(expected = "does not belong to this task graph")]
fn foreign_id_panics() {
    let mut first = TaskGraph::new();
    let mut second = TaskGraph::new();
    let _ = second.add_task("x");
    let id = first.add_task("y");
    let _ = second.name(id);
}

#[test]
fn error_type_is_well_behaved() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<CycleError>();

    let mut graph = TaskGraph::new();
    let a = graph.add_task("a");
    let err = graph.add_dependency(a, a).unwrap_err();
    let _ = err.backtrace();
    assert!(format!("{err:?}").contains("CycleError"));
}

#[test]
fn public_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<TaskGraph>();
    assert_send_sync::<TaskId>();
}
