//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds named tasks and the dependencies between them. Each
//! task is identified by a [`TaskId`], a small `Copy` handle returned from
//! [`TaskGraph::add_task`]. Task names are labels only; several tasks may
//! share a name, and only their ids tell them apart.
//!
//! Dependencies are directed: `graph.add_dependency(task, prerequisite)`
//! records that `task` may only run after `prerequisite` has run. The graph
//! is kept acyclic at all times. A dependency that would close a cycle,
//! including a task depending on itself, is rejected with a [`CycleError`]
//! and the graph is left unchanged. Because of this, [`TaskGraph::execution_order`]
//! always succeeds and always contains every task.
//!
//! The graph can be walked in both directions:
//!
//! - [`TaskGraph::prerequisites`] lists the tasks a task directly depends on,
//! - [`TaskGraph::dependents`] lists the tasks that directly depend on a task.
//!
//! Both lists are in the order the dependencies were added.
//!
//! # Examples
//!
//! ```
//! use taskgraph::TaskGraph;
//!
//! # fn main() -> Result<(), taskgraph::CycleError> {
//! let mut graph = TaskGraph::new();
//! let compile = graph.add_task("compile");
//! let test = graph.add_task("test");
//! let package = graph.add_task("package");
//!
//! graph.add_dependency(test, compile)?;
//! graph.add_dependency(package, compile)?;
//!
//! // `compile` must run before both of its dependents.
//! assert_eq!(graph.execution_order(), vec![compile, test, package]);
//! assert_eq!(graph.dependents(compile), vec![test, package]);
//! assert_eq!(graph.prerequisites(test), vec![compile]);
//!
//! // Closing the loop is rejected.
//! assert!(graph.add_dependency(compile, package).is_err());
//! # Ok(())
//! # }
//! ```
//!
//! # Task ids and graphs
//!
//! A [`TaskId`] is only meaningful for the graph that created it. Passing an
//! id that is out of range for a graph is a programming error and panics.
//! An id from a different graph that happens to be in range is not detected
//! and refers to whichever task has that position in this graph.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fmt;

/// Handle to a task inside a [`TaskGraph`].
///
/// Ids are cheap to copy and compare. Ids from the same graph are ordered
/// by the order in which their tasks were added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(u32);

impl TaskId {
    fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

#[derive(Debug, Clone)]
struct Task {
    name: String,
    prerequisites: Vec<TaskId>,
    dependents: Vec<TaskId>,
}

/// A set of named tasks and the acyclic dependencies between them.
///
/// See the [crate documentation](crate) for an overview.
#[derive(Debug, Clone, Default)]
pub struct TaskGraph {
    tasks: Vec<Task>,
}

impl TaskGraph {
    /// Creates an empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a task named `name` and returns its id.
    ///
    /// Names need not be unique; every call creates a distinct task.
    ///
    /// # Panics
    ///
    /// Panics if the graph already holds `u32::MAX` tasks.
    pub fn add_task(&mut self, name: impl Into<String>) -> TaskId {
        let raw = u32::try_from(self.tasks.len())
            .ok()
            .filter(|&n| n < u32::MAX)
            .expect("task graph cannot hold more than u32::MAX tasks");
        self.tasks.push(Task {
            name: name.into(),
            prerequisites: Vec::new(),
            dependents: Vec::new(),
        });
        TaskId(raw)
    }

    /// Records that `task` can only run after `prerequisite`.
    ///
    /// Adding a dependency that already exists succeeds and has no effect.
    ///
    /// # Errors
    ///
    /// Returns a [`CycleError`] if the dependency would create a cycle, that
    /// is, if `task` and `prerequisite` are the same task or `prerequisite`
    /// already depends on `task`, directly or transitively. The graph is
    /// unchanged in that case.
    ///
    /// # Panics
    ///
    /// Panics if either id does not belong to this graph.
    pub fn add_dependency(&mut self, task: TaskId, prerequisite: TaskId) -> Result<(), CycleError> {
        self.check(task);
        self.check(prerequisite);

        if self.depends_on(prerequisite, task) {
            return Err(CycleError::new(task, prerequisite));
        }
        if self.tasks[task.index()]
            .prerequisites
            .contains(&prerequisite)
        {
            return Ok(());
        }

        self.tasks[task.index()].prerequisites.push(prerequisite);
        self.tasks[prerequisite.index()].dependents.push(task);
        Ok(())
    }

    /// Returns all tasks in an order where each task follows its prerequisites.
    ///
    /// Among tasks whose prerequisites have all been emitted, the one added
    /// to the graph earliest comes first. The result is therefore fully
    /// deterministic, and a graph without dependencies yields its tasks in
    /// insertion order.
    #[must_use]
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut pending: Vec<usize> = self.tasks.iter().map(|t| t.prerequisites.len()).collect();
        let mut ready: BinaryHeap<Reverse<TaskId>> = self
            .ids()
            .filter(|id| pending[id.index()] == 0)
            .map(Reverse)
            .collect();
        let mut order = Vec::with_capacity(self.tasks.len());

        while let Some(Reverse(id)) = ready.pop() {
            order.push(id);
            for &dependent in &self.tasks[id.index()].dependents {
                let count = &mut pending[dependent.index()];
                *count -= 1;
                if *count == 0 {
                    ready.push(Reverse(dependent));
                }
            }
        }

        debug_assert_eq!(
            order.len(),
            self.tasks.len(),
            "task graph contains a cycle despite cycle checks on insertion"
        );
        order
    }

    /// Returns the name of task `id`.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn name(&self, id: TaskId) -> &str {
        &self.task(id).name
    }

    /// Returns the tasks that `id` directly depends on, in insertion order.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn prerequisites(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).prerequisites.clone()
    }

    /// Returns the tasks that directly depend on `id`, in insertion order.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn dependents(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).dependents.clone()
    }

    /// Returns the number of tasks in the graph.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// Returns `true` if the graph has no tasks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// Returns `true` if `from` depends on `to`, directly or transitively, or is `to`.
    fn depends_on(&self, from: TaskId, to: TaskId) -> bool {
        let mut visited = vec![false; self.tasks.len()];
        let mut stack = vec![from];
        while let Some(id) = stack.pop() {
            if id == to {
                return true;
            }
            if !std::mem::replace(&mut visited[id.index()], true) {
                stack.extend_from_slice(&self.tasks[id.index()].prerequisites);
            }
        }
        false
    }

    fn ids(&self) -> impl Iterator<Item = TaskId> {
        // `add_task` guarantees the count fits in `u32`.
        (0..self.tasks.len()).map(|i| TaskId(u32::try_from(i).expect("task count fits in u32")))
    }

    fn task(&self, id: TaskId) -> &Task {
        self.check(id);
        &self.tasks[id.index()]
    }

    fn check(&self, id: TaskId) {
        assert!(
            id.index() < self.tasks.len(),
            "task id {id} does not belong to this graph (graph has {} tasks)",
            self.tasks.len()
        );
    }
}

/// Error returned when a dependency would introduce a cycle.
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

    /// Returns the task that was meant to gain a prerequisite.
    #[must_use]
    pub fn task(&self) -> TaskId {
        self.task
    }

    /// Returns the prerequisite that was rejected.
    #[must_use]
    pub fn prerequisite(&self) -> TaskId {
        self.prerequisite
    }

    /// Returns `true` if the rejected dependency was a task depending on itself.
    #[must_use]
    pub fn is_self_dependency(&self) -> bool {
        self.task == self.prerequisite
    }
}

impl fmt::Display for CycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_self_dependency() {
            write!(f, "task {} cannot depend on itself", self.task)?;
        } else {
            write!(
                f,
                "making task {} depend on task {} would create a cycle",
                self.task, self.prerequisite
            )?;
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nBacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for CycleError {}
