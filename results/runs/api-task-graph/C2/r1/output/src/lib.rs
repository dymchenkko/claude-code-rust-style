//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds named tasks and the dependencies between them. A
//! dependency says that one task can only run after another (its
//! *prerequisite*). The graph is always acyclic: dependencies that would
//! introduce a cycle are rejected with a [`CycleError`].
//!
//! The graph can be walked in both directions, from a task to its
//! [prerequisites](TaskGraph::prerequisites) and from a task to its
//! [dependents](TaskGraph::dependents).
//!
//! # Example
//!
//! ```
//! use taskgraph::TaskGraph;
//!
//! let mut graph = TaskGraph::new();
//! let compile = graph.add_task("compile");
//! let link = graph.add_task("link");
//! let test = graph.add_task("test");
//!
//! graph.add_dependency(link, compile)?;
//! graph.add_dependency(test, link)?;
//!
//! assert_eq!(graph.execution_order(), vec![compile, link, test]);
//! assert_eq!(graph.dependents(compile), vec![link]);
//! assert_eq!(graph.prerequisites(test), vec![link]);
//!
//! // Closing the loop is rejected and leaves the graph unchanged.
//! assert!(graph.add_dependency(compile, test).is_err());
//! # Ok::<(), taskgraph::CycleError>(())
//! ```

use std::backtrace::Backtrace;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};
use std::fmt;

/// A handle to a task in a [`TaskGraph`].
///
/// Handles are cheap to copy and compare. A handle is only meaningful for the
/// graph that created it; passing it to a different graph is a programming
/// error and may panic or refer to an unrelated task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskId(usize);

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

#[derive(Debug)]
struct Task {
    name: String,
    /// Tasks this task depends on, in the order the dependencies were added.
    prerequisites: Vec<TaskId>,
    /// Tasks depending on this task, in the order the dependencies were added.
    dependents: Vec<TaskId>,
}

/// A directed acyclic graph of tasks and their dependencies.
#[derive(Debug, Default)]
pub struct TaskGraph {
    tasks: Vec<Task>,
}

impl TaskGraph {
    /// Creates an empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a task and returns its handle.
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
    /// Returns a [`CycleError`] if the dependency would create a cycle,
    /// including when `task` and `prerequisite` are the same task. The graph
    /// is left unchanged in that case.
    ///
    /// # Panics
    ///
    /// Panics if either handle does not belong to this graph.
    pub fn add_dependency(&mut self, task: TaskId, prerequisite: TaskId) -> Result<(), CycleError> {
        self.check(task);
        self.check(prerequisite);

        if self.tasks[task.0].prerequisites.contains(&prerequisite) {
            return Ok(());
        }
        // A cycle forms iff `prerequisite` already (transitively) depends on `task`.
        if self.depends_on(prerequisite, task) {
            return Err(CycleError::new(task, prerequisite));
        }

        self.tasks[task.0].prerequisites.push(prerequisite);
        self.tasks[prerequisite.0].dependents.push(task);
        Ok(())
    }

    /// Returns all tasks ordered so every task follows its prerequisites.
    ///
    /// Among tasks that become ready at the same time, earlier-added tasks
    /// come first.
    #[must_use]
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut pending: Vec<usize> = self.tasks.iter().map(|t| t.prerequisites.len()).collect();
        let mut ready: BinaryHeap<Reverse<TaskId>> = self
            .ids()
            .filter(|id| pending[id.0] == 0)
            .map(Reverse)
            .collect();
        let mut order = Vec::with_capacity(self.tasks.len());

        while let Some(Reverse(id)) = ready.pop() {
            order.push(id);
            for &dependent in &self.tasks[id.0].dependents {
                pending[dependent.0] -= 1;
                if pending[dependent.0] == 0 {
                    ready.push(Reverse(dependent));
                }
            }
        }

        debug_assert_eq!(order.len(), self.tasks.len(), "graph must be acyclic");
        order
    }

    /// Returns the name of a task.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn name(&self, id: TaskId) -> &str {
        &self.task(id).name
    }

    /// Returns the tasks that directly depend on `id`.
    ///
    /// Tasks are listed in the order the dependencies were added.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn dependents(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).dependents.clone()
    }

    /// Returns the tasks that `id` directly depends on.
    ///
    /// Tasks are listed in the order the dependencies were added.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn prerequisites(&self, id: TaskId) -> Vec<TaskId> {
        self.task(id).prerequisites.clone()
    }

    /// Returns the handles of all tasks, in the order they were added.
    pub fn ids(&self) -> impl ExactSizeIterator<Item = TaskId> + use<> {
        (0..self.tasks.len()).map(TaskId)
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

    /// Returns `true` if `from` transitively depends on `to` (or is `to`).
    fn depends_on(&self, from: TaskId, to: TaskId) -> bool {
        // A set rather than a dense bitmap keeps the cost proportional to the
        // part of the graph actually reached, not to the graph size.
        let mut visited = HashSet::new();
        let mut stack = vec![from];
        while let Some(id) = stack.pop() {
            if id == to {
                return true;
            }
            if visited.insert(id) {
                stack.extend(&self.tasks[id.0].prerequisites);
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
            "task {id} does not belong to this graph ({} tasks)",
            self.tasks.len()
        );
    }
}

/// The error returned when a dependency would create a cycle.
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

    /// Returns the task whose dependency was rejected.
    #[must_use]
    pub fn task(&self) -> TaskId {
        self.task
    }

    /// Returns the prerequisite that was rejected.
    #[must_use]
    pub fn prerequisite(&self) -> TaskId {
        self.prerequisite
    }

    /// Returns the backtrace captured when the error was created.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for CycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.task == self.prerequisite {
            write!(f, "task {} cannot depend on itself", self.task)
        } else {
            write!(
                f,
                "making task {} depend on task {} would create a cycle",
                self.task, self.prerequisite
            )
        }
    }
}

impl std::error::Error for CycleError {}
