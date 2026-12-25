//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds named tasks and the dependencies between them. Tasks
//! are referred to by [`TaskId`] handles, which are cheap to copy, compare, and
//! hash. The graph is always acyclic: [`TaskGraph::add_dependency`] rejects any
//! edge that would introduce a cycle and leaves the graph untouched.
//!
//! The graph can be walked in both directions:
//!
//! - [`TaskGraph::prerequisites`] lists what a task needs to run first.
//! - [`TaskGraph::dependents`] lists what directly needs a task.
//!
//! [`TaskGraph::execution_order`] produces a deterministic schedule in which
//! every task appears after all of its prerequisites.
//!
//! # Examples
//!
//! ```
//! use taskgraph::TaskGraph;
//!
//! let mut graph = TaskGraph::new();
//! let fetch = graph.add_task("fetch");
//! let compile = graph.add_task("compile");
//! let link = graph.add_task("link");
//!
//! graph.add_dependency(compile, fetch)?;
//! graph.add_dependency(link, compile)?;
//!
//! // `fetch` depending on `link` would close the loop, so it is rejected.
//! assert!(graph.add_dependency(fetch, link).is_err());
//!
//! assert_eq!(graph.execution_order(), vec![fetch, compile, link]);
//! assert_eq!(graph.dependents(fetch), vec![compile]);
//! assert_eq!(graph.prerequisites(link), vec![compile]);
//! # Ok::<(), taskgraph::CycleError>(())
//! ```

use std::backtrace::Backtrace;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};

/// Source of unique graph identities, used to catch `TaskId`s that are passed
/// to a graph other than the one that created them.
static NEXT_GRAPH_ID: AtomicU32 = AtomicU32::new(0);

/// A handle to a task in a [`TaskGraph`].
///
/// `TaskId`s are small (8 bytes), `Copy`, and implement `Eq`, `Ord`, and `Hash`,
/// so they can be stored freely and used as map keys.
///
/// A `TaskId` is only meaningful for the graph that returned it (and clones of
/// that graph). Passing it to an unrelated graph is a programming error and
/// causes a panic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId {
    graph: u32,
    index: u32,
}

impl TaskId {
    fn index(self) -> usize {
        // `u32` always fits in `usize` on supported (32- and 64-bit) targets.
        self.index as usize
    }
}

/// A directed acyclic graph of named tasks.
///
/// See the [crate-level documentation](crate) for an overview.
///
/// Cloning a graph produces an independent copy; `TaskId`s obtained before the
/// clone remain valid for both copies.
#[derive(Clone, Debug)]
pub struct TaskGraph {
    id: u32,
    names: Vec<String>,
    /// `prerequisites[t]` lists the tasks `t` depends on, in insertion order.
    prerequisites: Vec<Vec<u32>>,
    /// `dependents[t]` lists the tasks that depend on `t`, in insertion order.
    dependents: Vec<Vec<u32>>,
}

impl TaskGraph {
    /// Creates an empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self {
            id: NEXT_GRAPH_ID.fetch_add(1, Ordering::Relaxed),
            names: Vec::new(),
            prerequisites: Vec::new(),
            dependents: Vec::new(),
        }
    }

    /// Adds a task named `name` and returns its handle.
    ///
    /// Names need not be unique; every call creates a distinct task.
    ///
    /// # Panics
    ///
    /// Panics if the graph already holds `u32::MAX` tasks.
    pub fn add_task(&mut self, name: impl Into<String>) -> TaskId {
        let index = u32::try_from(self.names.len())
            .ok()
            .filter(|&i| i < u32::MAX)
            .expect("task graph cannot hold more than u32::MAX tasks");
        self.names.push(name.into());
        self.prerequisites.push(Vec::new());
        self.dependents.push(Vec::new());
        TaskId {
            graph: self.id,
            index,
        }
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
    /// Panics if either id does not belong to this graph.
    ///
    /// # Examples
    ///
    /// ```
    /// use taskgraph::TaskGraph;
    ///
    /// let mut graph = TaskGraph::new();
    /// let a = graph.add_task("a");
    /// let b = graph.add_task("b");
    ///
    /// graph.add_dependency(b, a).unwrap();
    /// let err = graph.add_dependency(a, b).unwrap_err();
    /// assert_eq!(err.task(), a);
    /// assert_eq!(err.prerequisite(), b);
    /// ```
    pub fn add_dependency(&mut self, task: TaskId, prerequisite: TaskId) -> Result<(), CycleError> {
        self.check(task);
        self.check(prerequisite);

        if self.prerequisites[task.index()].contains(&prerequisite.index) {
            return Ok(());
        }
        if self.depends_on(prerequisite, task) {
            return Err(CycleError {
                task,
                prerequisite,
                task_name: self.names[task.index()].clone(),
                prerequisite_name: self.names[prerequisite.index()].clone(),
                backtrace: Backtrace::capture(),
            });
        }

        self.prerequisites[task.index()].push(prerequisite.index);
        self.dependents[prerequisite.index()].push(task.index);
        Ok(())
    }

    /// Returns every task in an order where each task follows all of its
    /// prerequisites.
    ///
    /// The order is deterministic: whenever several tasks are ready at the same
    /// time, the one added earliest comes first.
    #[must_use]
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut pending: Vec<usize> = self.prerequisites.iter().map(Vec::len).collect();
        // `add_task` keeps the task count within `u32`, so zipping with a
        // `u32` counter covers every task.
        let mut ready: BinaryHeap<Reverse<u32>> = (0u32..)
            .zip(&pending)
            .filter(|&(_, &n)| n == 0)
            .map(|(i, _)| Reverse(i))
            .collect();

        let mut order = Vec::with_capacity(self.names.len());
        while let Some(Reverse(index)) = ready.pop() {
            order.push(self.id(index));
            for &dependent in &self.dependents[index as usize] {
                let count = &mut pending[dependent as usize];
                *count -= 1;
                if *count == 0 {
                    ready.push(Reverse(dependent));
                }
            }
        }

        debug_assert_eq!(
            order.len(),
            self.names.len(),
            "graph invariant violated: cycle present"
        );
        order
    }

    /// Returns the name of `id`.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn name(&self, id: TaskId) -> &str {
        self.check(id);
        &self.names[id.index()]
    }

    /// Returns the tasks that directly depend on `id`, in the order those
    /// dependencies were added.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn dependents(&self, id: TaskId) -> Vec<TaskId> {
        self.check(id);
        self.dependents[id.index()]
            .iter()
            .map(|&i| self.id(i))
            .collect()
    }

    /// Returns the tasks that `id` directly depends on, in the order those
    /// dependencies were added.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn prerequisites(&self, id: TaskId) -> Vec<TaskId> {
        self.check(id);
        self.prerequisites[id.index()]
            .iter()
            .map(|&i| self.id(i))
            .collect()
    }

    /// Returns the number of tasks in the graph.
    #[must_use]
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Returns `true` if the graph has no tasks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Returns `true` if `task` transitively depends on `target` (or is it).
    fn depends_on(&self, task: TaskId, target: TaskId) -> bool {
        // Iterative DFS so long dependency chains cannot overflow the stack.
        let mut visited = vec![false; self.names.len()];
        let mut stack = vec![task.index];
        while let Some(index) = stack.pop() {
            if index == target.index {
                return true;
            }
            let seen = &mut visited[index as usize];
            if !*seen {
                *seen = true;
                stack.extend(&self.prerequisites[index as usize]);
            }
        }
        false
    }

    fn check(&self, id: TaskId) {
        assert!(
            id.graph == self.id && id.index() < self.names.len(),
            "{id:?} does not belong to this task graph"
        );
    }

    fn id(&self, index: u32) -> TaskId {
        TaskId {
            graph: self.id,
            index,
        }
    }
}

impl Default for TaskGraph {
    fn default() -> Self {
        Self::new()
    }
}

/// Error returned by [`TaskGraph::add_dependency`] when the requested
/// dependency would create a cycle.
pub struct CycleError {
    task: TaskId,
    prerequisite: TaskId,
    task_name: String,
    prerequisite_name: String,
    backtrace: Backtrace,
}

impl CycleError {
    /// The task that was meant to gain a prerequisite.
    #[must_use]
    pub fn task(&self) -> TaskId {
        self.task
    }

    /// The prerequisite that was rejected.
    #[must_use]
    pub fn prerequisite(&self) -> TaskId {
        self.prerequisite
    }

    /// Returns `true` if the rejected dependency was a task depending on itself.
    #[must_use]
    pub fn is_self_dependency(&self) -> bool {
        self.task == self.prerequisite
    }

    /// The backtrace captured when the error was created.
    ///
    /// Only populated when backtraces are enabled (e.g. `RUST_BACKTRACE=1`).
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Debug for CycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CycleError")
            .field("task", &self.task)
            .field("task_name", &self.task_name)
            .field("prerequisite", &self.prerequisite)
            .field("prerequisite_name", &self.prerequisite_name)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for CycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_self_dependency() {
            write!(f, "task `{}` cannot depend on itself", self.task_name)
        } else {
            write!(
                f,
                "task `{}` cannot depend on `{}`: `{}` already depends on `{}`",
                self.task_name, self.prerequisite_name, self.prerequisite_name, self.task_name
            )
        }
    }
}

impl std::error::Error for CycleError {}

#[cfg(test)]
mod tests;
