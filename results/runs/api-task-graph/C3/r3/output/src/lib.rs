//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds a set of named tasks and the dependencies between
//! them. Tasks are referred to through [`TaskId`] handles returned by
//! [`TaskGraph::add_task`]. A dependency states that one task can only run
//! after another one (its *prerequisite*) has run.
//!
//! The graph is always acyclic: [`TaskGraph::add_dependency`] rejects any edge
//! that would close a cycle with a [`CycleError`] and leaves the graph
//! untouched. Because of this, [`TaskGraph::execution_order`] always succeeds.
//!
//! The graph can be walked in both directions:
//!
//! - [`TaskGraph::prerequisites`] lists the tasks a task directly depends on,
//! - [`TaskGraph::dependents`] lists the tasks that directly depend on a task.
//!
//! Both lists are ordered by when the dependency was added.
//!
//! # Ordering guarantees
//!
//! [`TaskGraph::execution_order`] returns every task exactly once, with each
//! task placed after all of its prerequisites. Whenever several tasks are
//! ready to run at the same time, the one added to the graph first comes
//! first. The order is therefore fully deterministic for a given sequence of
//! calls.
//!
//! # Examples
//!
//! ```
//! use taskgraph::TaskGraph;
//!
//! # fn main() -> Result<(), taskgraph::CycleError> {
//! let mut graph = TaskGraph::new();
//! let compile = graph.add_task("compile");
//! let link = graph.add_task("link");
//! let test = graph.add_task("test");
//!
//! graph.add_dependency(link, compile)?;
//! graph.add_dependency(test, link)?;
//!
//! assert_eq!(graph.execution_order(), [compile, link, test]);
//! assert_eq!(graph.dependents(compile), [link]);
//! assert_eq!(graph.prerequisites(test), [link]);
//!
//! // Closing the loop is rejected.
//! assert!(graph.add_dependency(compile, test).is_err());
//! # Ok(())
//! # }
//! ```

use std::backtrace::Backtrace;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fmt;

/// A handle to a task inside a [`TaskGraph`].
///
/// Handles are cheap to copy and compare. A handle is only meaningful for the
/// graph that created it; handles are ordered by the time their task was added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(u32);

impl TaskId {
    fn index(self) -> usize {
        // `u32` always fits into `usize` on supported (32/64-bit) targets.
        self.0 as usize
    }
}

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Error returned when a dependency would introduce a cycle.
///
/// This includes a task depending on itself. The graph is left unchanged when
/// this error is returned.
#[derive(Debug)]
pub struct CycleError {
    task: TaskId,
    prerequisite: TaskId,
    backtrace: Backtrace,
}

impl CycleError {
    fn new(task: TaskId, prerequisite: TaskId) -> Self {
        Self {
            task,
            prerequisite,
            backtrace: Backtrace::capture(),
        }
    }

    /// The task that was meant to receive the new prerequisite.
    #[must_use]
    pub fn task(&self) -> TaskId {
        self.task
    }

    /// The prerequisite whose addition was rejected.
    #[must_use]
    pub fn prerequisite(&self) -> TaskId {
        self.prerequisite
    }
}

impl fmt::Display for CycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.task == self.prerequisite {
            write!(f, "task {} cannot depend on itself", self.task)?;
        } else {
            write!(
                f,
                "making task {} depend on {} would create a cycle",
                self.task, self.prerequisite
            )?;
        }
        write!(f, "\n{}", self.backtrace)
    }
}

impl std::error::Error for CycleError {}

#[derive(Debug, Clone)]
struct Node {
    name: String,
    /// Tasks this node depends on, in insertion order.
    prerequisites: Vec<TaskId>,
    /// Tasks depending on this node, in insertion order.
    dependents: Vec<TaskId>,
}

/// A directed acyclic graph of named tasks and their dependencies.
///
/// See the [crate documentation](crate) for an overview.
#[derive(Debug, Clone, Default)]
pub struct TaskGraph {
    nodes: Vec<Node>,
}

impl TaskGraph {
    /// Creates an empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a task named `name` and returns its handle.
    ///
    /// Names need not be unique; each call creates a distinct task.
    ///
    /// # Panics
    ///
    /// Panics if the graph already holds `u32::MAX` tasks.
    pub fn add_task(&mut self, name: impl Into<String>) -> TaskId {
        let id = u32::try_from(self.nodes.len())
            .ok()
            .filter(|&i| i != u32::MAX)
            .expect("task graph exceeded the maximum of u32::MAX tasks");
        self.nodes.push(Node {
            name: name.into(),
            prerequisites: Vec::new(),
            dependents: Vec::new(),
        });
        TaskId(id)
    }

    /// Records that `task` can only run after `prerequisite`.
    ///
    /// Adding a dependency that already exists is a no-op and succeeds.
    ///
    /// # Errors
    ///
    /// Returns a [`CycleError`] if `task == prerequisite`, or if
    /// `prerequisite` already depends (directly or transitively) on `task`.
    /// The graph is left unchanged in that case.
    ///
    /// # Panics
    ///
    /// Panics if either handle does not belong to this graph.
    pub fn add_dependency(&mut self, task: TaskId, prerequisite: TaskId) -> Result<(), CycleError> {
        self.check(task);
        self.check(prerequisite);

        if self.depends_on(prerequisite, task) {
            return Err(CycleError::new(task, prerequisite));
        }
        if self.nodes[task.index()]
            .prerequisites
            .contains(&prerequisite)
        {
            return Ok(());
        }
        self.nodes[task.index()].prerequisites.push(prerequisite);
        self.nodes[prerequisite.index()].dependents.push(task);
        Ok(())
    }

    /// Returns all tasks ordered so that each comes after its prerequisites.
    ///
    /// Among tasks that become ready at the same time, earlier-added tasks
    /// come first.
    #[must_use]
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut pending: Vec<usize> = self.nodes.iter().map(|n| n.prerequisites.len()).collect();
        let mut ready: BinaryHeap<Reverse<TaskId>> = self
            .ids()
            .filter(|id| pending[id.index()] == 0)
            .map(Reverse)
            .collect();
        let mut order = Vec::with_capacity(self.nodes.len());

        while let Some(Reverse(id)) = ready.pop() {
            order.push(id);
            for &dependent in &self.nodes[id.index()].dependents {
                let count = &mut pending[dependent.index()];
                *count -= 1;
                if *count == 0 {
                    ready.push(Reverse(dependent));
                }
            }
        }

        debug_assert_eq!(
            order.len(),
            self.nodes.len(),
            "task graph contains a cycle despite cycle checks"
        );
        order
    }

    /// Returns the name of the task `id`.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn name(&self, id: TaskId) -> &str {
        &self.node(id).name
    }

    /// Returns the tasks that directly depend on `id`, in insertion order.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn dependents(&self, id: TaskId) -> Vec<TaskId> {
        self.node(id).dependents.clone()
    }

    /// Returns the tasks `id` directly depends on, in insertion order.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn prerequisites(&self, id: TaskId) -> Vec<TaskId> {
        self.node(id).prerequisites.clone()
    }

    /// Returns the number of tasks in the graph.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Returns `true` if the graph holds no tasks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Returns an iterator over all task handles in insertion order.
    #[must_use]
    pub fn ids(&self) -> impl ExactSizeIterator<Item = TaskId> + use<> {
        // `add_task` keeps the task count below `u32::MAX`, so the fallback
        // is never taken.
        let end = u32::try_from(self.nodes.len()).unwrap_or(u32::MAX);
        (0..end).map(TaskId)
    }

    /// Returns `true` if `from` depends on `to`, directly or transitively.
    fn depends_on(&self, from: TaskId, to: TaskId) -> bool {
        let mut visited = vec![false; self.nodes.len()];
        let mut stack = vec![from];
        while let Some(id) = stack.pop() {
            if id == to {
                return true;
            }
            if std::mem::replace(&mut visited[id.index()], true) {
                continue;
            }
            stack.extend(self.nodes[id.index()].prerequisites.iter().copied());
        }
        false
    }

    fn check(&self, id: TaskId) {
        assert!(
            id.index() < self.nodes.len(),
            "task {id} does not belong to this graph (graph has {} tasks)",
            self.nodes.len()
        );
    }

    fn node(&self, id: TaskId) -> &Node {
        self.check(id);
        &self.nodes[id.index()]
    }
}
