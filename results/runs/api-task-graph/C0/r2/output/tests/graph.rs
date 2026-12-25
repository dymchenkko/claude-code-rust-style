use taskgraph::{CycleError, TaskGraph, TaskId};

#[test]
fn empty_graph() {
    let g = TaskGraph::new();
    assert!(g.is_empty());
    assert_eq!(g.len(), 0);
    assert!(g.execution_order().is_empty());
}

#[test]
fn names_need_not_be_unique() {
    let mut g = TaskGraph::new();
    let a = g.add_task("build");
    let b = g.add_task(String::from("build"));
    assert_ne!(a, b);
    assert_eq!(g.name(a), "build");
    assert_eq!(g.name(b), "build");
    assert_eq!(g.len(), 2);
}

#[test]
fn independent_tasks_run_in_insertion_order() {
    let mut g = TaskGraph::new();
    let ids: Vec<_> = (0..5).map(|i| g.add_task(format!("t{i}"))).collect();
    assert_eq!(g.execution_order(), ids);
}

#[test]
fn prerequisites_come_first() {
    let mut g = TaskGraph::new();
    let link = g.add_task("link");
    let compile = g.add_task("compile");
    g.add_dependency(link, compile).unwrap();
    assert_eq!(g.execution_order(), vec![compile, link]);
}

#[test]
fn ties_broken_by_insertion_order_as_tasks_become_ready() {
    // a <- c, b independent, d independent. After a runs, c becomes ready,
    // but b (added earlier) is still preferred over c.
    let mut g = TaskGraph::new();
    let a = g.add_task("a");
    let b = g.add_task("b");
    let c = g.add_task("c");
    let d = g.add_task("d");
    g.add_dependency(c, a).unwrap();
    assert_eq!(g.execution_order(), vec![a, b, c, d]);

    // Make the early task wait on the late one.
    let mut g = TaskGraph::new();
    let a = g.add_task("a");
    let b = g.add_task("b");
    let c = g.add_task("c");
    g.add_dependency(a, c).unwrap();
    assert_eq!(g.execution_order(), vec![b, c, a]);
}

#[test]
fn diamond() {
    let mut g = TaskGraph::new();
    let top = g.add_task("top");
    let left = g.add_task("left");
    let right = g.add_task("right");
    let base = g.add_task("base");
    g.add_dependency(top, left).unwrap();
    g.add_dependency(top, right).unwrap();
    g.add_dependency(left, base).unwrap();
    g.add_dependency(right, base).unwrap();
    assert_eq!(g.execution_order(), vec![base, left, right, top]);
    assert_eq!(g.dependents(base), vec![left, right]);
    assert_eq!(g.prerequisites(top), vec![left, right]);
}

#[test]
fn dependents_in_dependency_insertion_order() {
    let mut g = TaskGraph::new();
    let base = g.add_task("base");
    let x = g.add_task("x");
    let y = g.add_task("y");
    let z = g.add_task("z");
    g.add_dependency(z, base).unwrap();
    g.add_dependency(x, base).unwrap();
    g.add_dependency(y, base).unwrap();
    assert_eq!(g.dependents(base), vec![z, x, y]);
    assert!(g.dependents(z).is_empty());
}

#[test]
fn walking_both_directions() {
    let mut g = TaskGraph::new();
    let a = g.add_task("a");
    let b = g.add_task("b");
    let c = g.add_task("c");
    g.add_dependency(b, a).unwrap();
    g.add_dependency(c, b).unwrap();

    assert_eq!(g.prerequisites(c), vec![b]);
    assert_eq!(g.prerequisites(b), vec![a]);
    assert!(g.prerequisites(a).is_empty());

    assert_eq!(g.dependents(a), vec![b]);
    assert_eq!(g.dependents(b), vec![c]);
    assert!(g.dependents(c).is_empty());
}

#[test]
fn duplicate_dependency_is_noop() {
    let mut g = TaskGraph::new();
    let a = g.add_task("a");
    let b = g.add_task("b");
    g.add_dependency(b, a).unwrap();
    g.add_dependency(b, a).unwrap();
    assert_eq!(g.dependents(a), vec![b]);
    assert_eq!(g.prerequisites(b), vec![a]);
    assert_eq!(g.execution_order(), vec![a, b]);
}

#[test]
fn self_dependency_rejected() {
    let mut g = TaskGraph::new();
    let a = g.add_task("a");
    let err = g.add_dependency(a, a).unwrap_err();
    assert_eq!(
        err,
        CycleError {
            task: a,
            prerequisite: a,
            path: vec![a]
        }
    );
    assert!(g.dependents(a).is_empty());
    assert!(g.prerequisites(a).is_empty());
    assert_eq!(g.execution_order(), vec![a]);
    assert!(err.to_string().contains("itself"));
}

#[test]
fn direct_cycle_rejected_and_graph_unchanged() {
    let mut g = TaskGraph::new();
    let a = g.add_task("a");
    let b = g.add_task("b");
    g.add_dependency(b, a).unwrap();
    let err = g.add_dependency(a, b).unwrap_err();
    assert_eq!(err.path, vec![b, a]);
    assert_eq!(g.dependents(a), vec![b]);
    assert!(g.dependents(b).is_empty());
    assert!(g.prerequisites(a).is_empty());
    assert_eq!(g.execution_order(), vec![a, b]);
}

#[test]
fn transitive_cycle_rejected_with_path() {
    let mut g = TaskGraph::new();
    let a = g.add_task("a");
    let b = g.add_task("b");
    let c = g.add_task("c");
    let d = g.add_task("d");
    g.add_dependency(b, a).unwrap();
    g.add_dependency(c, b).unwrap();
    g.add_dependency(d, c).unwrap();

    let err = g.add_dependency(a, d).unwrap_err();
    assert_eq!(err.task, a);
    assert_eq!(err.prerequisite, d);
    assert_eq!(err.path, vec![d, c, b, a]);
    assert!(g.prerequisites(a).is_empty());
    assert!(g.dependents(d).is_empty());
    assert_eq!(g.execution_order(), vec![a, b, c, d]);

    // The graph is still usable afterwards.
    let e = g.add_task("e");
    g.add_dependency(a, e).unwrap();
    assert_eq!(g.execution_order(), vec![e, a, b, c, d]);
}

#[test]
fn non_cyclic_edge_between_branches_allowed() {
    // Two branches off a common base; linking them one way is fine.
    let mut g = TaskGraph::new();
    let base = g.add_task("base");
    let x = g.add_task("x");
    let y = g.add_task("y");
    g.add_dependency(x, base).unwrap();
    g.add_dependency(y, base).unwrap();
    g.add_dependency(x, y).unwrap();
    assert!(g.add_dependency(y, x).is_err());
    assert_eq!(g.execution_order(), vec![base, y, x]);
}

#[test]
#[should_panic(expected = "does not belong")]
fn foreign_id_panics() {
    let mut big = TaskGraph::new();
    big.add_task("a");
    let foreign = big.add_task("b");
    let mut small = TaskGraph::new();
    small.add_task("only");
    let _ = small.name(foreign);
}

#[test]
fn task_id_is_copy_and_hashable() {
    use std::collections::HashSet;
    let mut g = TaskGraph::new();
    let a = g.add_task("a");
    let copy: TaskId = a;
    let set: HashSet<TaskId> = [a, copy].into_iter().collect();
    assert_eq!(set.len(), 1);
}

/// Pseudo-random graphs: every accepted edge is respected by the order, every
/// rejected edge really would have closed a cycle, and the order picks the
/// smallest ready task at every step.
#[test]
fn random_graphs_respect_invariants() {
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    let mut rand = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };

    for _ in 0..200 {
        let n = 1 + rand(25);
        let mut g = TaskGraph::new();
        let ids: Vec<_> = (0..n).map(|i| g.add_task(i.to_string())).collect();
        let mut edges: Vec<(TaskId, TaskId)> = Vec::new();

        for _ in 0..rand(3 * n + 1) {
            let t = ids[rand(n)];
            let p = ids[rand(n)];
            let before = g.execution_order();
            match g.add_dependency(t, p) {
                Ok(()) => {
                    if !edges.contains(&(t, p)) {
                        edges.push((t, p));
                    }
                }
                Err(e) => {
                    assert_eq!(g.execution_order(), before);
                    // path goes prerequisite -> ... -> task along existing edges
                    assert_eq!(e.path.first(), Some(&p));
                    assert_eq!(e.path.last(), Some(&t));
                    for w in e.path.windows(2) {
                        assert!(edges.contains(&(w[0], w[1])));
                    }
                }
            }
        }

        let order = g.execution_order();
        assert_eq!(order.len(), n);
        let pos = |id: TaskId| order.iter().position(|&x| x == id).unwrap();
        for &(t, p) in &edges {
            assert!(pos(p) < pos(t));
        }

        // Greedy tie-break check: at each step the chosen task is the
        // earliest-added among those whose prerequisites are all done.
        let mut done = vec![false; n];
        for &chosen in &order {
            let smallest_ready = ids
                .iter()
                .copied()
                .find(|&id| {
                    !done[ids.iter().position(|&x| x == id).unwrap()]
                        && g.prerequisites(id)
                            .iter()
                            .all(|&p| done[ids.iter().position(|&x| x == p).unwrap()])
                })
                .unwrap();
            assert_eq!(chosen, smallest_ready);
            done[ids.iter().position(|&x| x == chosen).unwrap()] = true;
        }

        for &id in &ids {
            for d in g.dependents(id) {
                assert!(g.prerequisites(d).contains(&id));
            }
        }
    }
}
