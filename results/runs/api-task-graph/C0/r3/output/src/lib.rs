//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds named tasks and "runs after" relationships between
//! them. The graph is always acyclic: [`TaskGraph::add_dependency`] rejects any
//! edge that would introduce a cycle and leaves the graph untouched.
//!
//! ```
//! use taskgraph::TaskGraph;
//!
//! let mut g = TaskGraph::new();
//! let compile = g.add_task("compile");
//! let test = g.add_task("test");
//! g.add_dependency(test, compile).unwrap();
//!
//! assert_eq!(g.execution_order(), vec![compile, test]);
//! assert_eq!(g.dependents(compile), vec![test]);
//! assert_eq!(g.prerequisites(test), vec![compile]);
//! assert!(g.add_dependency(compile, test).is_err());
//! ```

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fmt;

/// A handle to a task in a [`TaskGraph`].
///
/// Handles are cheap to copy and compare. A handle is only meaningful for the
/// graph that created it; using it with another graph may refer to a
/// different task or panic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(usize);

impl TaskId {
    /// The zero-based position of this task in insertion order.
    pub fn index(self) -> usize {
        self.0
    }
}

/// Why [`TaskGraph::add_dependency`] refused to add an edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DependencyError {
    /// The edge would make the graph cyclic. A task depending on itself is
    /// reported this way too.
    Cycle { task: TaskId, prerequisite: TaskId },
    /// One of the handles does not belong to this graph.
    UnknownTask(TaskId),
}

impl fmt::Display for DependencyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DependencyError::Cycle { task, prerequisite } if task == prerequisite => {
                write!(f, "task {} cannot depend on itself", task.0)
            }
            DependencyError::Cycle { task, prerequisite } => write!(
                f,
                "making task {} depend on task {} would create a cycle",
                task.0, prerequisite.0
            ),
            DependencyError::UnknownTask(id) => {
                write!(f, "task {} does not belong to this graph", id.0)
            }
        }
    }
}

impl std::error::Error for DependencyError {}

#[derive(Debug, Clone)]
struct Task {
    name: String,
    /// Tasks this one must run after, in the order the edges were added.
    prerequisites: Vec<TaskId>,
    /// Tasks that must run after this one, in the order the edges were added.
    dependents: Vec<TaskId>,
}

/// A directed acyclic graph of tasks.
#[derive(Debug, Clone, Default)]
pub struct TaskGraph {
    tasks: Vec<Task>,
}

impl TaskGraph {
    /// Creates an empty graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a task and returns its handle. Names need not be unique.
    pub fn add_task(&mut self, name: impl Into<String>) -> TaskId {
        let id = TaskId(self.tasks.len());
        self.tasks.push(Task {
            name: name.into(),
            prerequisites: Vec::new(),
            dependents: Vec::new(),
        });
        id
    }

    /// Records that `task` can only run after `prerequisite`.
    ///
    /// Fails without modifying the graph if the edge would create a cycle
    /// (including `task == prerequisite`) or if either handle is unknown.
    /// Adding an edge that already exists succeeds and changes nothing.
    pub fn add_dependency(
        &mut self,
        task: TaskId,
        prerequisite: TaskId,
    ) -> Result<(), DependencyError> {
        self.check(task)?;
        self.check(prerequisite)?;
        if self.tasks[task.0].prerequisites.contains(&prerequisite) {
            return Ok(());
        }
        // The new edge closes a cycle iff `task` is already a (transitive)
        // prerequisite of `prerequisite`, or they're the same task.
        if self.reaches_via_prerequisites(prerequisite, task) {
            return Err(DependencyError::Cycle { task, prerequisite });
        }
        self.tasks[task.0].prerequisites.push(prerequisite);
        self.tasks[prerequisite.0].dependents.push(task);
        Ok(())
    }

    /// Returns every task, each after all of its prerequisites. Among tasks
    /// that become ready at the same time, earlier-added tasks come first.
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut remaining: Vec<usize> = self.tasks.iter().map(|t| t.prerequisites.len()).collect();
        let mut ready: BinaryHeap<Reverse<TaskId>> = (0..self.tasks.len())
            .filter(|&i| remaining[i] == 0)
            .map(|i| Reverse(TaskId(i)))
            .collect();
        let mut order = Vec::with_capacity(self.tasks.len());
        while let Some(Reverse(id)) = ready.pop() {
            order.push(id);
            for &dep in &self.tasks[id.0].dependents {
                remaining[dep.0] -= 1;
                if remaining[dep.0] == 0 {
                    ready.push(Reverse(dep));
                }
            }
        }
        debug_assert_eq!(order.len(), self.tasks.len(), "graph must be acyclic");
        order
    }

    /// The name given to `id` when it was added.
    ///
    /// # Panics
    /// If `id` does not belong to this graph.
    pub fn name(&self, id: TaskId) -> &str {
        &self.tasks[id.0].name
    }

    /// Tasks that directly depend on `id`, in the order the dependencies were
    /// added.
    ///
    /// # Panics
    /// If `id` does not belong to this graph.
    pub fn dependents(&self, id: TaskId) -> Vec<TaskId> {
        self.tasks[id.0].dependents.clone()
    }

    /// Tasks that `id` directly depends on, in the order the dependencies
    /// were added.
    ///
    /// # Panics
    /// If `id` does not belong to this graph.
    pub fn prerequisites(&self, id: TaskId) -> Vec<TaskId> {
        self.tasks[id.0].prerequisites.clone()
    }

    /// Number of tasks in the graph.
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// Whether the graph has no tasks.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// All task handles in insertion order.
    pub fn tasks(&self) -> impl Iterator<Item = TaskId> + '_ {
        (0..self.tasks.len()).map(TaskId)
    }

    fn check(&self, id: TaskId) -> Result<(), DependencyError> {
        if id.0 < self.tasks.len() {
            Ok(())
        } else {
            Err(DependencyError::UnknownTask(id))
        }
    }

    /// Whether `target` is `start` or a transitive prerequisite of `start`.
    fn reaches_via_prerequisites(&self, start: TaskId, target: TaskId) -> bool {
        let mut seen = vec![false; self.tasks.len()];
        let mut stack = vec![start];
        seen[start.0] = true;
        while let Some(id) = stack.pop() {
            if id == target {
                return true;
            }
            for &p in &self.tasks[id.0].prerequisites {
                if !seen[p.0] {
                    seen[p.0] = true;
                    stack.push(p);
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asserts every task appears once and after all its prerequisites.
    fn assert_valid_order(g: &TaskGraph, order: &[TaskId]) {
        assert_eq!(order.len(), g.len());
        let mut pos = vec![usize::MAX; g.len()];
        for (i, id) in order.iter().enumerate() {
            assert_eq!(pos[id.0], usize::MAX, "task listed twice");
            pos[id.0] = i;
        }
        for id in g.tasks() {
            for p in g.prerequisites(id) {
                assert!(pos[p.0] < pos[id.0], "{p:?} must come before {id:?}");
            }
        }
    }

    #[test]
    fn empty_graph() {
        let g = TaskGraph::new();
        assert!(g.is_empty());
        assert!(g.execution_order().is_empty());
    }

    #[test]
    fn names_and_duplicate_names() {
        let mut g = TaskGraph::new();
        let a = g.add_task("build");
        let b = g.add_task(String::from("build"));
        assert_ne!(a, b);
        assert_eq!(g.name(a), "build");
        assert_eq!(g.name(b), "build");
    }

    #[test]
    fn independent_tasks_keep_insertion_order() {
        let mut g = TaskGraph::new();
        let ids: Vec<_> = (0..5).map(|i| g.add_task(format!("t{i}"))).collect();
        assert_eq!(g.execution_order(), ids);
    }

    #[test]
    fn prerequisites_come_first() {
        let mut g = TaskGraph::new();
        let test = g.add_task("test");
        let compile = g.add_task("compile");
        let fetch = g.add_task("fetch");
        g.add_dependency(test, compile).unwrap();
        g.add_dependency(compile, fetch).unwrap();
        assert_eq!(g.execution_order(), vec![fetch, compile, test]);
    }

    #[test]
    fn ties_broken_by_insertion_order_as_tasks_become_ready() {
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let b = g.add_task("b");
        let c = g.add_task("c");
        let d = g.add_task("d");
        g.add_dependency(a, d).unwrap();
        g.add_dependency(b, c).unwrap();
        // Initially ready: {c, d}. c runs, making b ready; b was added before
        // d so it goes next. Then d, which finally unblocks a.
        let order = g.execution_order();
        assert_valid_order(&g, &order);
        assert_eq!(order, vec![c, b, d, a]);
    }

    #[test]
    fn newly_ready_earlier_task_jumps_ahead() {
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let b = g.add_task("b");
        let c = g.add_task("c");
        let d = g.add_task("d");
        g.add_dependency(a, b).unwrap();
        // Ready: b, c, d. b runs, then a is ready and beats c and d.
        assert_eq!(g.execution_order(), vec![b, a, c, d]);
    }

    #[test]
    fn diamond() {
        let mut g = TaskGraph::new();
        let top = g.add_task("top");
        let left = g.add_task("left");
        let right = g.add_task("right");
        let bottom = g.add_task("bottom");
        g.add_dependency(left, top).unwrap();
        g.add_dependency(right, top).unwrap();
        g.add_dependency(bottom, right).unwrap();
        g.add_dependency(bottom, left).unwrap();
        assert_eq!(g.execution_order(), vec![top, left, right, bottom]);
        assert_eq!(g.dependents(top), vec![left, right]);
        assert_eq!(g.prerequisites(bottom), vec![right, left]);
    }

    #[test]
    fn dependents_in_edge_insertion_order() {
        let mut g = TaskGraph::new();
        let base = g.add_task("base");
        let x = g.add_task("x");
        let y = g.add_task("y");
        let z = g.add_task("z");
        g.add_dependency(z, base).unwrap();
        g.add_dependency(x, base).unwrap();
        g.add_dependency(y, base).unwrap();
        assert_eq!(g.dependents(base), vec![z, x, y]);
        assert!(g.dependents(x).is_empty());
    }

    #[test]
    fn both_directions_are_consistent() {
        let mut g = TaskGraph::new();
        let ids: Vec<_> = (0..6).map(|i| g.add_task(format!("t{i}"))).collect();
        for &(t, p) in &[(1, 0), (2, 0), (3, 1), (3, 2), (5, 4), (4, 0)] {
            g.add_dependency(ids[t], ids[p]).unwrap();
        }
        for a in g.tasks() {
            for b in g.dependents(a) {
                assert!(g.prerequisites(b).contains(&a));
            }
            for b in g.prerequisites(a) {
                assert!(g.dependents(b).contains(&a));
            }
        }
        assert_valid_order(&g, &g.execution_order());
    }

    #[test]
    fn self_dependency_rejected() {
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        assert_eq!(
            g.add_dependency(a, a),
            Err(DependencyError::Cycle {
                task: a,
                prerequisite: a
            })
        );
        assert!(g.dependents(a).is_empty());
        assert!(g.prerequisites(a).is_empty());
    }

    #[test]
    fn direct_cycle_rejected_and_graph_unchanged() {
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let b = g.add_task("b");
        g.add_dependency(b, a).unwrap();
        let err = g.add_dependency(a, b).unwrap_err();
        assert_eq!(
            err,
            DependencyError::Cycle {
                task: a,
                prerequisite: b
            }
        );
        assert_eq!(g.dependents(a), vec![b]);
        assert!(g.dependents(b).is_empty());
        assert!(g.prerequisites(a).is_empty());
        assert_eq!(g.execution_order(), vec![a, b]);
    }

    #[test]
    fn transitive_cycle_rejected_and_graph_unchanged() {
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let b = g.add_task("b");
        let c = g.add_task("c");
        let d = g.add_task("d");
        g.add_dependency(b, a).unwrap();
        g.add_dependency(c, b).unwrap();
        g.add_dependency(d, c).unwrap();
        let before = g.execution_order();
        assert!(matches!(
            g.add_dependency(a, d),
            Err(DependencyError::Cycle { .. })
        ));
        assert_eq!(g.execution_order(), before);
        assert!(g.prerequisites(a).is_empty());
        assert!(g.dependents(d).is_empty());
        // Non-cyclic shortcut edge is still fine.
        g.add_dependency(d, a).unwrap();
        assert_eq!(g.execution_order(), vec![a, b, c, d]);
    }

    #[test]
    fn duplicate_edge_is_noop() {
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
    fn unknown_task_rejected() {
        let mut other = TaskGraph::new();
        other.add_task("x");
        let foreign = other.add_task("y");
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        assert_eq!(
            g.add_dependency(a, foreign),
            Err(DependencyError::UnknownTask(foreign))
        );
        assert_eq!(
            g.add_dependency(foreign, a),
            Err(DependencyError::UnknownTask(foreign))
        );
        assert!(g.dependents(a).is_empty());
    }

    #[test]
    fn error_messages() {
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let b = g.add_task("b");
        g.add_dependency(b, a).unwrap();
        assert!(
            g.add_dependency(a, a)
                .unwrap_err()
                .to_string()
                .contains("itself")
        );
        assert!(
            g.add_dependency(a, b)
                .unwrap_err()
                .to_string()
                .contains("cycle")
        );
    }

    #[test]
    fn larger_graph_order_is_valid() {
        let mut g = TaskGraph::new();
        let n = 50;
        let ids: Vec<_> = (0..n).map(|i| g.add_task(format!("t{i}"))).collect();
        // Pseudo-random edges; keep only the ones the graph accepts.
        let mut seed = 12345u64;
        for _ in 0..300 {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let t = (seed >> 33) as usize % n;
            let p = (seed >> 13) as usize % n;
            let _ = g.add_dependency(ids[t], ids[p]);
        }
        assert_valid_order(&g, &g.execution_order());
    }
}
