//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds named tasks and the dependencies between them. The
//! graph is kept acyclic at all times: [`TaskGraph::add_dependency`] rejects
//! any edge that would introduce a cycle, so [`TaskGraph::execution_order`]
//! always succeeds.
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
/// graph that created it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(usize);

/// The reason [`TaskGraph::add_dependency`] rejected a dependency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DependencyError {
    /// The dependency would create a cycle, including a task depending on
    /// itself.
    Cycle {
        /// The task that was to gain the prerequisite.
        task: TaskId,
        /// The prerequisite that already (transitively) depends on `task`.
        prerequisite: TaskId,
    },
    /// The handle does not refer to a task in this graph.
    UnknownTask(TaskId),
}

impl fmt::Display for DependencyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cycle { task, prerequisite } if task == prerequisite => {
                write!(f, "task {} cannot depend on itself", task.0)
            }
            Self::Cycle { task, prerequisite } => write!(
                f,
                "making task {} depend on task {} would create a cycle",
                task.0, prerequisite.0
            ),
            Self::UnknownTask(id) => write!(f, "unknown task {}", id.0),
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
    /// Adding a dependency that already exists succeeds and changes nothing.
    ///
    /// # Errors
    ///
    /// Returns [`DependencyError::Cycle`] if the dependency would create a
    /// cycle (including `task == prerequisite`), and
    /// [`DependencyError::UnknownTask`] if either handle is not from this
    /// graph. On error the graph is left unchanged.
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
        if self.depends_on(prerequisite, task) {
            return Err(DependencyError::Cycle { task, prerequisite });
        }
        self.tasks[task.0].prerequisites.push(prerequisite);
        self.tasks[prerequisite.0].dependents.push(task);
        Ok(())
    }

    /// Returns every task, ordered so that each task comes after all of its
    /// prerequisites.
    ///
    /// Among tasks that are ready to run at the same time, earlier-added tasks
    /// come first.
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut remaining: Vec<usize> = self.tasks.iter().map(|t| t.prerequisites.len()).collect();
        let mut ready: BinaryHeap<Reverse<TaskId>> = (0..self.tasks.len())
            .filter(|&i| remaining[i] == 0)
            .map(|i| Reverse(TaskId(i)))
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

    /// Returns the name of task `id`.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not from this graph.
    pub fn name(&self, id: TaskId) -> &str {
        &self.task(id).name
    }

    /// Returns the tasks that directly depend on `id`, in the order the
    /// dependencies were added.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not from this graph.
    pub fn dependents(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).dependents.clone()
    }

    /// Returns the tasks that `id` directly depends on, in the order the
    /// dependencies were added.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not from this graph.
    pub fn prerequisites(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).prerequisites.clone()
    }

    /// Returns the number of tasks in the graph.
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// Returns whether the graph has no tasks.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    fn task(&self, id: TaskId) -> &Task {
        self.tasks
            .get(id.0)
            .unwrap_or_else(|| panic!("unknown task {}", id.0))
    }

    fn check(&self, id: TaskId) -> Result<(), DependencyError> {
        if id.0 < self.tasks.len() {
            Ok(())
        } else {
            Err(DependencyError::UnknownTask(id))
        }
    }

    /// Returns whether `from` is `to` or transitively depends on `to`.
    fn depends_on(&self, from: TaskId, to: TaskId) -> bool {
        let mut visited = vec![false; self.tasks.len()];
        let mut stack = vec![from];
        while let Some(id) = stack.pop() {
            if id == to {
                return true;
            }
            if std::mem::replace(&mut visited[id.0], true) {
                continue;
            }
            stack.extend(&self.tasks[id.0].prerequisites);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asserts that every task in `order` appears after all its prerequisites.
    fn assert_valid_order(graph: &TaskGraph, order: &[TaskId]) {
        assert_eq!(order.len(), graph.len());
        let mut position = vec![usize::MAX; graph.len()];
        for (i, id) in order.iter().enumerate() {
            assert_eq!(position[id.0], usize::MAX, "task {id:?} repeated");
            position[id.0] = i;
        }
        for &id in order {
            for prerequisite in graph.prerequisites(id) {
                assert!(position[prerequisite.0] < position[id.0]);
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
    fn add_task_returns_distinct_ids_for_duplicate_names() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("build");
        let b = graph.add_task("build");
        assert_ne!(a, b);
        assert_eq!(graph.name(a), "build");
        assert_eq!(graph.name(b), "build");
        assert_eq!(graph.len(), 2);
    }

    #[test]
    fn add_task_accepts_owned_and_borrowed_names() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task(String::from("b"));
        assert_eq!(graph.name(a), "a");
        assert_eq!(graph.name(b), "b");
    }

    #[test]
    fn independent_tasks_run_in_insertion_order() {
        let mut graph = TaskGraph::new();
        let ids: Vec<_> = (0..5).map(|i| graph.add_task(i.to_string())).collect();
        assert_eq!(graph.execution_order(), ids);
    }

    #[test]
    fn prerequisite_runs_before_task_added_earlier() {
        let mut graph = TaskGraph::new();
        let test = graph.add_task("test");
        let build = graph.add_task("build");
        graph.add_dependency(test, build).unwrap();
        assert_eq!(graph.execution_order(), vec![build, test]);
    }

    #[test]
    fn ready_ties_break_by_insertion_order() {
        // d depends on a; b and c are free. Once a runs, b, c and d are all
        // ready, so they come out in insertion order.
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        let c = graph.add_task("c");
        let d = graph.add_task("d");
        graph.add_dependency(d, a).unwrap();
        assert_eq!(graph.execution_order(), vec![a, b, c, d]);
    }

    #[test]
    fn newly_ready_earlier_task_precedes_later_ready_task() {
        // a and b depend on c. Initially only c and d are ready, so c runs
        // first. Then a, b and d are all ready and run in insertion order,
        // even though d became ready earlier.
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        let c = graph.add_task("c");
        let d = graph.add_task("d");
        graph.add_dependency(a, c).unwrap();
        graph.add_dependency(b, c).unwrap();
        assert_eq!(graph.execution_order(), vec![c, a, b, d]);
    }

    #[test]
    fn diamond_order() {
        let mut graph = TaskGraph::new();
        let top = graph.add_task("top");
        let left = graph.add_task("left");
        let right = graph.add_task("right");
        let bottom = graph.add_task("bottom");
        graph.add_dependency(left, bottom).unwrap();
        graph.add_dependency(right, bottom).unwrap();
        graph.add_dependency(top, left).unwrap();
        graph.add_dependency(top, right).unwrap();
        let order = graph.execution_order();
        assert_eq!(order, vec![bottom, left, right, top]);
        assert_valid_order(&graph, &order);
    }

    #[test]
    fn self_dependency_is_rejected() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let err = graph.add_dependency(a, a).unwrap_err();
        assert_eq!(
            err,
            DependencyError::Cycle {
                task: a,
                prerequisite: a
            }
        );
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
        assert_eq!(
            err,
            DependencyError::Cycle {
                task: b,
                prerequisite: a
            }
        );
        assert_eq!(graph.prerequisites(a), vec![b]);
        assert!(graph.prerequisites(b).is_empty());
        assert_eq!(graph.dependents(b), vec![a]);
        assert!(graph.dependents(a).is_empty());
        assert_eq!(graph.execution_order(), vec![b, a]);
    }

    #[test]
    fn transitive_cycle_is_rejected() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        let c = graph.add_task("c");
        graph.add_dependency(a, b).unwrap();
        graph.add_dependency(b, c).unwrap();
        assert!(matches!(
            graph.add_dependency(c, a),
            Err(DependencyError::Cycle { .. })
        ));
        assert!(graph.prerequisites(c).is_empty());
        assert!(graph.dependents(a).is_empty());
        assert_eq!(graph.execution_order(), vec![c, b, a]);
    }

    #[test]
    fn graph_stays_usable_after_rejected_cycle() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        let c = graph.add_task("c");
        graph.add_dependency(a, b).unwrap();
        assert!(graph.add_dependency(b, a).is_err());
        graph.add_dependency(b, c).unwrap();
        assert_eq!(graph.execution_order(), vec![c, b, a]);
    }

    #[test]
    fn duplicate_dependency_is_a_no_op() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        graph.add_dependency(a, b).unwrap();
        graph.add_dependency(a, b).unwrap();
        assert_eq!(graph.prerequisites(a), vec![b]);
        assert_eq!(graph.dependents(b), vec![a]);
        assert_eq!(graph.execution_order(), vec![b, a]);
    }

    #[test]
    fn dependents_are_in_dependency_insertion_order() {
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
    fn prerequisites_are_in_dependency_insertion_order() {
        let mut graph = TaskGraph::new();
        let top = graph.add_task("top");
        let x = graph.add_task("x");
        let y = graph.add_task("y");
        graph.add_dependency(top, y).unwrap();
        graph.add_dependency(top, x).unwrap();
        assert_eq!(graph.prerequisites(top), vec![y, x]);
    }

    #[test]
    fn dependents_and_prerequisites_are_inverse() {
        let mut graph = TaskGraph::new();
        let ids: Vec<_> = (0..6).map(|i| graph.add_task(i.to_string())).collect();
        for &(t, p) in &[(1, 0), (2, 0), (3, 1), (3, 2), (5, 4), (4, 0)] {
            graph.add_dependency(ids[t], ids[p]).unwrap();
        }
        for &id in &ids {
            for dependent in graph.dependents(id) {
                assert!(graph.prerequisites(dependent).contains(&id));
            }
            for prerequisite in graph.prerequisites(id) {
                assert!(graph.dependents(prerequisite).contains(&id));
            }
        }
        assert_valid_order(&graph, &graph.execution_order());
    }

    #[test]
    fn unknown_task_is_rejected() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let mut other = TaskGraph::new();
        other.add_task("x");
        let foreign = other.add_task("y");
        assert_eq!(
            graph.add_dependency(a, foreign),
            Err(DependencyError::UnknownTask(foreign))
        );
        assert_eq!(
            graph.add_dependency(foreign, a),
            Err(DependencyError::UnknownTask(foreign))
        );
        assert!(graph.prerequisites(a).is_empty());
    }

    #[test]
    #[should_panic(expected = "unknown task")]
    fn name_of_unknown_task_panics() {
        let mut other = TaskGraph::new();
        let id = other.add_task("x");
        TaskGraph::new().name(id);
    }

    #[test]
    fn long_chain_orders_correctly() {
        let mut graph = TaskGraph::new();
        let ids: Vec<_> = (0..1000).map(|i| graph.add_task(i.to_string())).collect();
        // Each task depends on the next, so the order is reversed.
        for pair in ids.windows(2) {
            graph.add_dependency(pair[0], pair[1]).unwrap();
        }
        let expected: Vec<_> = ids.iter().rev().copied().collect();
        assert_eq!(graph.execution_order(), expected);
        assert!(graph.add_dependency(ids[999], ids[0]).is_err());
    }

    #[test]
    fn error_messages() {
        let a = TaskId(0);
        let b = TaskId(1);
        assert_eq!(
            DependencyError::Cycle {
                task: a,
                prerequisite: a
            }
            .to_string(),
            "task 0 cannot depend on itself"
        );
        assert_eq!(
            DependencyError::Cycle {
                task: a,
                prerequisite: b
            }
            .to_string(),
            "making task 0 depend on task 1 would create a cycle"
        );
        assert_eq!(
            DependencyError::UnknownTask(b).to_string(),
            "unknown task 1"
        );
    }
}
