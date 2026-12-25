//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds named tasks and "runs after" edges between them. The
//! graph is always acyclic: [`TaskGraph::add_dependency`] rejects any edge that
//! would introduce a cycle and leaves the graph untouched.
//!
//! ```
//! use taskgraph::TaskGraph;
//!
//! let mut g = TaskGraph::new();
//! let compile = g.add_task("compile");
//! let link = g.add_task("link");
//! g.add_dependency(link, compile).unwrap();
//!
//! assert_eq!(g.execution_order(), vec![compile, link]);
//! assert_eq!(g.dependents(compile), vec![link]);
//! assert_eq!(g.prerequisites(link), vec![compile]);
//! assert!(g.add_dependency(compile, link).is_err());
//! ```

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fmt;

/// Handle to a task within a [`TaskGraph`].
///
/// Handles are cheap to copy and compare. A handle is only meaningful for the
/// graph that created it; passing it to a different graph is a logic error and
/// may panic or refer to an unrelated task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskId(u32);

/// Error returned by [`TaskGraph::add_dependency`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DependencyError {
    /// The dependency would make the graph cyclic. `task == prerequisite` for
    /// a self-dependency.
    Cycle { task: TaskId, prerequisite: TaskId },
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
        }
    }
}

impl std::error::Error for DependencyError {}

#[derive(Debug, Clone)]
struct Task {
    name: String,
    /// Direct prerequisites, in the order the dependencies were added.
    prerequisites: Vec<TaskId>,
    /// Direct dependents, in the order the dependencies were added.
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
        let id = TaskId(u32::try_from(self.tasks.len()).expect("too many tasks"));
        self.tasks.push(Task {
            name: name.into(),
            prerequisites: Vec::new(),
            dependents: Vec::new(),
        });
        id
    }

    /// Records that `task` can only run after `prerequisite`.
    ///
    /// Returns an error, leaving the graph unchanged, if the edge would create
    /// a cycle (including `task == prerequisite`). Adding a dependency that
    /// already exists is a no-op and succeeds.
    ///
    /// # Panics
    /// Panics if either handle does not belong to this graph.
    pub fn add_dependency(
        &mut self,
        task: TaskId,
        prerequisite: TaskId,
    ) -> Result<(), DependencyError> {
        self.check(task);
        self.check(prerequisite);
        if self.depends_on(prerequisite, task) {
            return Err(DependencyError::Cycle { task, prerequisite });
        }
        if self.tasks[task.index()].prerequisites.contains(&prerequisite) {
            return Ok(());
        }
        self.tasks[task.index()].prerequisites.push(prerequisite);
        self.tasks[prerequisite.index()].dependents.push(task);
        Ok(())
    }

    /// Returns every task in an order where each task follows all of its
    /// prerequisites. Among tasks that become ready at the same time, the one
    /// added earlier comes first.
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut remaining: Vec<usize> =
            self.tasks.iter().map(|t| t.prerequisites.len()).collect();
        let mut ready: BinaryHeap<Reverse<TaskId>> = self
            .ids()
            .filter(|id| remaining[id.index()] == 0)
            .map(Reverse)
            .collect();
        let mut order = Vec::with_capacity(self.tasks.len());
        while let Some(Reverse(id)) = ready.pop() {
            order.push(id);
            for &dep in &self.tasks[id.index()].dependents {
                remaining[dep.index()] -= 1;
                if remaining[dep.index()] == 0 {
                    ready.push(Reverse(dep));
                }
            }
        }
        debug_assert_eq!(order.len(), self.tasks.len(), "graph must be acyclic");
        order
    }

    /// Returns the name of a task.
    ///
    /// # Panics
    /// Panics if `id` does not belong to this graph.
    pub fn name(&self, id: TaskId) -> &str {
        &self.task(id).name
    }

    /// Returns the tasks that directly depend on `id`, in the order those
    /// dependencies were added.
    ///
    /// # Panics
    /// Panics if `id` does not belong to this graph.
    pub fn dependents(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).dependents.clone()
    }

    /// Returns the direct prerequisites of `id`, in the order those
    /// dependencies were added.
    ///
    /// # Panics
    /// Panics if `id` does not belong to this graph.
    pub fn prerequisites(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).prerequisites.clone()
    }

    /// Returns the number of tasks in the graph.
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// Returns `true` if the graph has no tasks.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// Iterates over all task handles in the order they were added.
    pub fn ids(&self) -> impl Iterator<Item = TaskId> + '_ {
        (0..self.tasks.len() as u32).map(TaskId)
    }

    /// Returns `true` if `task` transitively depends on `prerequisite`
    /// (or they are the same task).
    fn depends_on(&self, task: TaskId, prerequisite: TaskId) -> bool {
        let mut visited = vec![false; self.tasks.len()];
        let mut stack = vec![task];
        while let Some(id) = stack.pop() {
            if id == prerequisite {
                return true;
            }
            if std::mem::replace(&mut visited[id.index()], true) {
                continue;
            }
            stack.extend(&self.tasks[id.index()].prerequisites);
        }
        false
    }

    fn task(&self, id: TaskId) -> &Task {
        self.check(id);
        &self.tasks[id.index()]
    }

    fn check(&self, id: TaskId) {
        assert!(
            id.index() < self.tasks.len(),
            "TaskId {} does not belong to this graph",
            id.0
        );
    }
}

impl TaskId {
    fn index(self) -> usize {
        self.0 as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(g: &TaskGraph, ids: &[TaskId]) -> Vec<String> {
        ids.iter().map(|&id| g.name(id).to_string()).collect()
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
        let b = g.add_task("build");
        assert_ne!(a, b);
        assert_eq!(g.name(a), "build");
        assert_eq!(g.name(b), "build");
        assert_eq!(g.len(), 2);
    }

    #[test]
    fn independent_tasks_in_insertion_order() {
        let mut g = TaskGraph::new();
        let ids: Vec<_> = ["c", "a", "b"].iter().map(|n| g.add_task(*n)).collect();
        assert_eq!(g.execution_order(), ids);
    }

    #[test]
    fn prerequisites_come_first() {
        let mut g = TaskGraph::new();
        let link = g.add_task("link");
        let compile = g.add_task("compile");
        let fetch = g.add_task("fetch");
        g.add_dependency(link, compile).unwrap();
        g.add_dependency(compile, fetch).unwrap();
        assert_eq!(g.execution_order(), vec![fetch, compile, link]);
    }

    #[test]
    fn ties_broken_by_insertion_order() {
        // a, b, c, d added in order. d depends on a; c depends on b.
        // Ready initially: a, b. After a: d ready. After b: c ready.
        // Expected: a, b, c, d (c added before d).
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let b = g.add_task("b");
        let c = g.add_task("c");
        let d = g.add_task("d");
        g.add_dependency(d, a).unwrap();
        g.add_dependency(c, b).unwrap();
        assert_eq!(g.execution_order(), vec![a, b, c, d]);
    }

    #[test]
    fn earlier_ready_task_not_delayed_by_later_added_root() {
        // late root added after x; x becomes ready once a finishes, and x was
        // added before `late`, so x precedes it.
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let x = g.add_task("x");
        let late = g.add_task("late");
        g.add_dependency(x, a).unwrap();
        assert_eq!(g.execution_order(), vec![a, x, late]);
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
        assert_eq!(
            names(&g, &g.execution_order()),
            ["base", "left", "right", "top"]
        );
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
        assert!(g.dependents(x).is_empty());
        assert_eq!(g.prerequisites(z), vec![base]);
    }

    #[test]
    fn self_dependency_rejected() {
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let err = g.add_dependency(a, a).unwrap_err();
        assert_eq!(err, DependencyError::Cycle { task: a, prerequisite: a });
        assert!(g.dependents(a).is_empty());
        assert!(g.prerequisites(a).is_empty());
    }

    #[test]
    fn direct_cycle_rejected_and_graph_unchanged() {
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let b = g.add_task("b");
        g.add_dependency(b, a).unwrap();
        assert!(g.add_dependency(a, b).is_err());
        assert_eq!(g.dependents(a), vec![b]);
        assert!(g.dependents(b).is_empty());
        assert!(g.prerequisites(a).is_empty());
        assert_eq!(g.execution_order(), vec![a, b]);
    }

    #[test]
    fn transitive_cycle_rejected() {
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let b = g.add_task("b");
        let c = g.add_task("c");
        g.add_dependency(b, a).unwrap();
        g.add_dependency(c, b).unwrap();
        let err = g.add_dependency(a, c).unwrap_err();
        assert_eq!(err, DependencyError::Cycle { task: a, prerequisite: c });
        assert!(g.dependents(c).is_empty());
        assert_eq!(g.execution_order(), vec![a, b, c]);
        // Graph still usable afterwards.
        let d = g.add_task("d");
        g.add_dependency(d, c).unwrap();
        assert_eq!(g.execution_order(), vec![a, b, c, d]);
    }

    #[test]
    fn non_cyclic_reverse_edge_between_branches_allowed() {
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let b = g.add_task("b");
        let c = g.add_task("c");
        g.add_dependency(b, a).unwrap();
        g.add_dependency(c, a).unwrap();
        g.add_dependency(b, c).unwrap();
        assert_eq!(g.execution_order(), vec![a, c, b]);
    }

    #[test]
    fn duplicate_dependency_is_idempotent() {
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
    fn error_is_displayable() {
        let mut g = TaskGraph::new();
        let a = g.add_task("a");
        let msg = g.add_dependency(a, a).unwrap_err().to_string();
        assert!(msg.contains("itself"));
    }

    #[test]
    #[should_panic(expected = "does not belong")]
    fn foreign_id_panics() {
        let mut other = TaskGraph::new();
        other.add_task("x");
        let foreign = other.add_task("y");
        let g = TaskGraph::new();
        g.name(foreign);
    }

    #[test]
    fn large_chain() {
        let mut g = TaskGraph::new();
        let ids: Vec<_> = (0..2000).map(|i| g.add_task(format!("t{i}"))).collect();
        // Each task depends on the next one, so execution order is reversed.
        for w in ids.windows(2) {
            g.add_dependency(w[0], w[1]).unwrap();
        }
        let order = g.execution_order();
        assert_eq!(order, ids.iter().rev().copied().collect::<Vec<_>>());
        assert!(g.add_dependency(ids[1999], ids[0]).is_err());
    }
}
