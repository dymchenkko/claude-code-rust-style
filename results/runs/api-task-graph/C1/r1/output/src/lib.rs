//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds named tasks and the dependencies between them. The
//! graph is always acyclic: [`TaskGraph::add_dependency`] rejects any edge that
//! would introduce a cycle and leaves the graph untouched.
//!
//! ```
//! use taskgraph::TaskGraph;
//!
//! let mut graph = TaskGraph::new();
//! let compile = graph.add_task("compile");
//! let link = graph.add_task("link");
//! graph.add_dependency(link, compile).unwrap();
//!
//! assert_eq!(graph.execution_order(), vec![compile, link]);
//! assert_eq!(graph.dependents(compile), vec![link]);
//! assert_eq!(graph.prerequisites(link), vec![compile]);
//! ```

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::error::Error;
use std::fmt;

/// A handle to a task in a [`TaskGraph`].
///
/// Handles are cheap to copy and compare. A handle is only meaningful for the
/// graph that created it; passing it to a different graph is a logic error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(usize);

/// The reason [`TaskGraph::add_dependency`] rejected a dependency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DependencyError {
    /// The task was asked to depend on itself.
    SelfDependency(TaskId),
    /// The prerequisite already depends, directly or transitively, on the
    /// task, so adding the edge would create a cycle.
    Cycle {
        /// The task that would have gained the prerequisite.
        task: TaskId,
        /// The prerequisite that was rejected.
        prerequisite: TaskId,
    },
}

impl fmt::Display for DependencyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SelfDependency(id) => {
                write!(f, "task {} cannot depend on itself", id.0)
            }
            Self::Cycle { task, prerequisite } => write!(
                f,
                "making task {} depend on task {} would create a cycle",
                task.0, prerequisite.0
            ),
        }
    }
}

impl Error for DependencyError {}

#[derive(Debug)]
struct Task {
    name: String,
    /// Tasks this task depends on, in the order the dependencies were added.
    prerequisites: Vec<TaskId>,
    /// Tasks that depend on this task, in the order the dependencies were
    /// added.
    dependents: Vec<TaskId>,
}

/// A directed acyclic graph of tasks and their dependencies.
#[derive(Debug, Default)]
pub struct TaskGraph {
    tasks: Vec<Task>,
}

impl TaskGraph {
    /// Creates an empty graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a task named `name` and returns its handle.
    ///
    /// Names need not be unique; each call creates a distinct task.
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
    /// Adding a dependency that already exists is a no-op and succeeds.
    ///
    /// # Errors
    ///
    /// Returns an error, leaving the graph unchanged, if the dependency would
    /// create a cycle. This includes a task depending on itself.
    ///
    /// # Panics
    ///
    /// Panics if either handle does not belong to this graph.
    pub fn add_dependency(
        &mut self,
        task: TaskId,
        prerequisite: TaskId,
    ) -> Result<(), DependencyError> {
        self.check(task);
        self.check(prerequisite);
        if task == prerequisite {
            return Err(DependencyError::SelfDependency(task));
        }
        if self.tasks[task.0].prerequisites.contains(&prerequisite) {
            return Ok(());
        }
        if self.depends_on(prerequisite, task) {
            return Err(DependencyError::Cycle { task, prerequisite });
        }
        self.tasks[task.0].prerequisites.push(prerequisite);
        self.tasks[prerequisite.0].dependents.push(task);
        Ok(())
    }

    /// Returns every task in an order where each task comes after all of its
    /// prerequisites.
    ///
    /// Among tasks that become ready at the same time, tasks added earlier
    /// come first.
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut remaining: Vec<usize> = self.tasks.iter().map(|t| t.prerequisites.len()).collect();
        let mut ready: BinaryHeap<Reverse<TaskId>> = remaining
            .iter()
            .enumerate()
            .filter(|&(_, &count)| count == 0)
            .map(|(i, _)| Reverse(TaskId(i)))
            .collect();
        let mut order = Vec::with_capacity(self.tasks.len());
        while let Some(Reverse(id)) = ready.pop() {
            order.push(id);
            for &dependent in &self.tasks[id.0].dependents {
                remaining[dependent.0] -= 1;
                if remaining[dependent.0] == 0 {
                    ready.push(Reverse(dependent));
                }
            }
        }
        debug_assert_eq!(order.len(), self.tasks.len(), "graph has a cycle");
        order
    }

    /// Returns the name of the task.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    pub fn name(&self, id: TaskId) -> &str {
        &self.task(id).name
    }

    /// Returns the tasks that directly depend on `id`, in the order the
    /// dependencies were added.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    pub fn dependents(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).dependents.clone()
    }

    /// Returns the tasks that `id` directly depends on, in the order the
    /// dependencies were added.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    pub fn prerequisites(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).prerequisites.clone()
    }

    /// Returns the number of tasks in the graph.
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// Returns true if the graph has no tasks.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// Returns true if `from` depends on `to` directly or transitively.
    fn depends_on(&self, from: TaskId, to: TaskId) -> bool {
        let mut visited = vec![false; self.tasks.len()];
        let mut stack = vec![from];
        visited[from.0] = true;
        while let Some(id) = stack.pop() {
            if id == to {
                return true;
            }
            for &next in &self.tasks[id.0].prerequisites {
                if !visited[next.0] {
                    visited[next.0] = true;
                    stack.push(next);
                }
            }
        }
        false
    }

    fn task(&self, id: TaskId) -> &Task {
        self.check(id);
        &self.tasks[id.0]
    }

    fn check(&self, id: TaskId) {
        assert!(
            id.0 < self.tasks.len(),
            "TaskId({}) does not belong to this graph",
            id.0
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_graph_is_empty() {
        let graph = TaskGraph::new();
        assert!(graph.is_empty());
        assert_eq!(graph.len(), 0);
        assert!(graph.execution_order().is_empty());
    }

    #[test]
    fn add_task_returns_distinct_ids_for_duplicate_names() {
        let mut graph = TaskGraph::new();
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
        let ids: Vec<_> = (0..5).map(|i| graph.add_task(format!("t{i}"))).collect();
        assert_eq!(graph.execution_order(), ids);
    }

    #[test]
    fn prerequisites_come_first() {
        let mut graph = TaskGraph::new();
        let link = graph.add_task("link");
        let compile = graph.add_task("compile");
        graph.add_dependency(link, compile).unwrap();
        assert_eq!(graph.execution_order(), vec![compile, link]);
    }

    #[test]
    fn ready_ties_break_by_insertion_order() {
        // a -> c, b; d is independent but added last. After `a` runs, both
        // `b` and `c` become ready alongside `d`; insertion order decides.
        let mut graph = TaskGraph::new();
        let c = graph.add_task("c");
        let b = graph.add_task("b");
        let a = graph.add_task("a");
        let d = graph.add_task("d");
        graph.add_dependency(c, a).unwrap();
        graph.add_dependency(b, a).unwrap();
        assert_eq!(graph.execution_order(), vec![a, c, b, d]);
    }

    #[test]
    fn earlier_task_becoming_ready_later_jumps_ahead() {
        // `first` waits on `third`; once `third` runs, `first` precedes the
        // still-pending `fourth` because it was added earlier.
        let mut graph = TaskGraph::new();
        let first = graph.add_task("first");
        let second = graph.add_task("second");
        let third = graph.add_task("third");
        let fourth = graph.add_task("fourth");
        graph.add_dependency(first, third).unwrap();
        graph.add_dependency(second, third).unwrap();
        assert_eq!(graph.execution_order(), vec![third, first, second, fourth]);
    }

    #[test]
    fn diamond_order() {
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
    }

    #[test]
    fn self_dependency_is_rejected() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        assert_eq!(
            graph.add_dependency(a, a),
            Err(DependencyError::SelfDependency(a))
        );
        assert!(graph.dependents(a).is_empty());
        assert!(graph.prerequisites(a).is_empty());
    }

    #[test]
    fn direct_cycle_is_rejected_and_graph_unchanged() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        graph.add_dependency(a, b).unwrap();
        assert_eq!(
            graph.add_dependency(b, a),
            Err(DependencyError::Cycle {
                task: b,
                prerequisite: a
            })
        );
        assert_eq!(graph.dependents(b), vec![a]);
        assert!(graph.dependents(a).is_empty());
        assert_eq!(graph.prerequisites(a), vec![b]);
        assert!(graph.prerequisites(b).is_empty());
        assert_eq!(graph.execution_order(), vec![b, a]);
    }

    #[test]
    fn transitive_cycle_is_rejected() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        let c = graph.add_task("c");
        graph.add_dependency(b, a).unwrap();
        graph.add_dependency(c, b).unwrap();
        assert!(matches!(
            graph.add_dependency(a, c),
            Err(DependencyError::Cycle { .. })
        ));
        assert!(graph.prerequisites(a).is_empty());
        assert!(graph.dependents(c).is_empty());
        assert_eq!(graph.execution_order(), vec![a, b, c]);
    }

    #[test]
    fn shared_prerequisite_is_not_a_cycle() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        let c = graph.add_task("c");
        graph.add_dependency(b, a).unwrap();
        graph.add_dependency(c, a).unwrap();
        graph.add_dependency(c, b).unwrap();
        assert_eq!(graph.execution_order(), vec![a, b, c]);
    }

    #[test]
    fn dependents_in_order_added() {
        let mut graph = TaskGraph::new();
        let base = graph.add_task("base");
        let x = graph.add_task("x");
        let y = graph.add_task("y");
        let z = graph.add_task("z");
        graph.add_dependency(z, base).unwrap();
        graph.add_dependency(x, base).unwrap();
        graph.add_dependency(y, base).unwrap();
        assert_eq!(graph.dependents(base), vec![z, x, y]);
    }

    #[test]
    fn prerequisites_in_order_added() {
        let mut graph = TaskGraph::new();
        let top = graph.add_task("top");
        let x = graph.add_task("x");
        let y = graph.add_task("y");
        graph.add_dependency(top, y).unwrap();
        graph.add_dependency(top, x).unwrap();
        assert_eq!(graph.prerequisites(top), vec![y, x]);
    }

    #[test]
    fn duplicate_dependency_is_noop() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        graph.add_dependency(b, a).unwrap();
        graph.add_dependency(b, a).unwrap();
        assert_eq!(graph.dependents(a), vec![b]);
        assert_eq!(graph.prerequisites(b), vec![a]);
        assert_eq!(graph.execution_order(), vec![a, b]);
    }

    #[test]
    fn error_messages_are_readable() {
        let self_dep = DependencyError::SelfDependency(TaskId(3));
        assert_eq!(self_dep.to_string(), "task 3 cannot depend on itself");
        let cycle = DependencyError::Cycle {
            task: TaskId(1),
            prerequisite: TaskId(2),
        };
        assert_eq!(
            cycle.to_string(),
            "making task 1 depend on task 2 would create a cycle"
        );
    }

    #[test]
    #[should_panic(expected = "does not belong to this graph")]
    fn foreign_id_panics() {
        let mut other = TaskGraph::new();
        other.add_task("a");
        let foreign = other.add_task("b");
        let graph = TaskGraph::new();
        graph.name(foreign);
    }

    #[test]
    fn long_chain_orders_correctly() {
        let mut graph = TaskGraph::new();
        let ids: Vec<_> = (0..1000).map(|i| graph.add_task(format!("t{i}"))).collect();
        // Each task depends on the next one, so the order is reversed.
        for pair in ids.windows(2) {
            graph.add_dependency(pair[0], pair[1]).unwrap();
        }
        let mut expected = ids.clone();
        expected.reverse();
        assert_eq!(graph.execution_order(), expected);
        assert!(graph.add_dependency(ids[999], ids[0]).is_err());
    }
}
