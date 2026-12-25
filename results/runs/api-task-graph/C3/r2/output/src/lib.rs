//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds named tasks and the "must run after" relationships
//! between them. Tasks are referred to by [`TaskId`] handles, which are cheap
//! to copy, compare, and hash.
//!
//! The graph is always acyclic: [`TaskGraph::add_dependency`] rejects any edge
//! that would close a cycle with a [`CycleError`] and leaves the graph
//! untouched. Because of that, [`TaskGraph::execution_order`] can always
//! produce a complete ordering.
//!
//! # Walking the graph
//!
//! Edges can be followed in both directions:
//!
//! - [`TaskGraph::prerequisites`] lists the tasks a task directly waits for,
//! - [`TaskGraph::dependents`] lists the tasks directly waiting for a task.
//!
//! Both return tasks in the order the dependencies were added.
//!
//! # Ordering guarantees
//!
//! [`TaskGraph::execution_order`] is deterministic. Every task appears after
//! all of its prerequisites, and whenever several tasks are ready at the same
//! time, the one added to the graph earlier comes first.
//!
//! # Examples
//!
//! ```
//! use taskgraph::TaskGraph;
//!
//! # fn main() -> Result<(), taskgraph::CycleError> {
//! let mut graph = TaskGraph::new();
//! let link = graph.add_task("link");
//! let compile = graph.add_task("compile");
//! let codegen = graph.add_task("codegen");
//!
//! graph.add_dependency(link, compile)?;
//! graph.add_dependency(compile, codegen)?;
//!
//! // Closing the loop is rejected.
//! assert!(graph.add_dependency(codegen, link).is_err());
//!
//! let names: Vec<&str> = graph
//!     .execution_order()
//!     .into_iter()
//!     .map(|id| graph.name(id))
//!     .collect();
//! assert_eq!(names, ["codegen", "compile", "link"]);
//! # Ok(())
//! # }
//! ```

use std::backtrace::{Backtrace, BacktraceStatus};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fmt;

/// Handle to a task inside a [`TaskGraph`].
///
/// Handles are only meaningful for the graph that issued them. Passing a
/// handle to a different graph is a programming error; it either panics or
/// refers to an unrelated task.
///
/// Handles order by insertion: a task added earlier compares less than one
/// added later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

/// A directed acyclic graph of tasks and their dependencies.
///
/// See the [crate documentation](crate) for an overview and examples.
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

    /// Returns the number of tasks in the graph.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// Returns `true` if the graph contains no tasks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// Adds a task called `name` and returns its handle.
    ///
    /// Names need not be unique; each call creates a distinct task.
    ///
    /// # Panics
    ///
    /// Panics if the graph already holds `u32::MAX` tasks.
    pub fn add_task(&mut self, name: impl Into<String>) -> TaskId {
        let id = u32::try_from(self.tasks.len())
            .ok()
            .filter(|&n| n < u32::MAX)
            .map(TaskId)
            .expect("task graph cannot hold more than u32::MAX - 1 tasks");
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
    /// Returns a [`CycleError`] if the new dependency would create a cycle,
    /// including when `task == prerequisite`. The graph is left unchanged.
    ///
    /// # Panics
    ///
    /// Panics if either handle does not belong to this graph.
    pub fn add_dependency(&mut self, task: TaskId, prerequisite: TaskId) -> Result<(), CycleError> {
        self.check(task);
        self.check(prerequisite);

        if let Some(path) = self.prerequisite_path(prerequisite, task) {
            let mut cycle = Vec::with_capacity(path.len() + 1);
            cycle.push(task);
            cycle.extend(path);
            return Err(CycleError::new(cycle));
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

    /// Returns all tasks so that each comes after all of its prerequisites.
    ///
    /// Among tasks that are ready at the same time, earlier-added tasks come
    /// first, so the result is deterministic.
    #[must_use]
    #[expect(
        clippy::missing_panics_doc,
        reason = "only panics on an internal invariant violation"
    )]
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

        assert_eq!(
            order.len(),
            self.tasks.len(),
            "task graph contains a cycle despite cycle checks in add_dependency"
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

    /// Returns the tasks that `id` directly depends on, in the order added.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn prerequisites(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).prerequisites.clone()
    }

    /// Returns the tasks that directly depend on `id`, in the order added.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn dependents(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).dependents.clone()
    }

    /// Returns an iterator over all task handles in insertion order.
    #[expect(
        clippy::missing_panics_doc,
        reason = "only panics on an internal invariant violation"
    )]
    pub fn ids(&self) -> impl ExactSizeIterator<Item = TaskId> + use<> {
        // `add_task` guarantees the length fits in a `u32`.
        let len = u32::try_from(self.tasks.len()).expect("task count is bounded by add_task");
        (0..len).map(TaskId)
    }

    fn task(&self, id: TaskId) -> &Task {
        self.check(id);
        &self.tasks[id.index()]
    }

    fn check(&self, id: TaskId) {
        assert!(
            id.index() < self.tasks.len(),
            "task handle {id} does not belong to this graph (graph has {} tasks)",
            self.tasks.len()
        );
    }

    /// Finds a chain `from -> ... -> to` where each task depends on the next.
    ///
    /// Returns `None` if `from` does not (transitively) depend on `to`. A task
    /// is considered to reach itself, yielding `[from]`.
    fn prerequisite_path(&self, from: TaskId, to: TaskId) -> Option<Vec<TaskId>> {
        let mut parent: Vec<Option<TaskId>> = vec![None; self.tasks.len()];
        let mut visited = vec![false; self.tasks.len()];
        let mut stack = vec![from];
        visited[from.index()] = true;

        while let Some(current) = stack.pop() {
            if current == to {
                let mut path = vec![current];
                let mut node = current;
                while let Some(p) = parent[node.index()] {
                    path.push(p);
                    node = p;
                }
                path.reverse();
                return Some(path);
            }
            for &next in &self.tasks[current.index()].prerequisites {
                if !visited[next.index()] {
                    visited[next.index()] = true;
                    parent[next.index()] = Some(current);
                    stack.push(next);
                }
            }
        }
        None
    }
}

/// Error returned when a dependency would introduce a cycle.
///
/// The offending cycle is available through [`CycleError::cycle`].
pub struct CycleError {
    cycle: Vec<TaskId>,
    backtrace: Backtrace,
}

impl CycleError {
    fn new(cycle: Vec<TaskId>) -> Self {
        Self {
            cycle,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the task that was given the rejected prerequisite.
    #[must_use]
    pub fn task(&self) -> TaskId {
        self.cycle[0]
    }

    /// Returns the prerequisite that was rejected.
    #[must_use]
    pub fn prerequisite(&self) -> TaskId {
        self.cycle[1]
    }

    /// Returns the cycle the rejected dependency would have closed.
    ///
    /// Each task depends on the next one. The sequence starts and ends with
    /// [`task`](Self::task), and its second element is
    /// [`prerequisite`](Self::prerequisite). A self-dependency yields
    /// `[task, task]`.
    #[must_use]
    pub fn cycle(&self) -> &[TaskId] {
        &self.cycle
    }
}

impl fmt::Debug for CycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CycleError")
            .field("cycle", &self.cycle)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for CycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "making task {} depend on task {} would create a cycle: ",
            self.task(),
            self.prerequisite()
        )?;
        for (i, id) in self.cycle.iter().enumerate() {
            if i > 0 {
                f.write_str(" -> ")?;
            }
            write!(f, "{id}")?;
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for CycleError {}
