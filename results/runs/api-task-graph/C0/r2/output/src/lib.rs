//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds named tasks and the "runs after" relationships
//! between them. The graph is always acyclic: [`TaskGraph::add_dependency`]
//! refuses any edge that would introduce a cycle.
//!
//! ```
//! use taskgraph::TaskGraph;
//!
//! let mut g = TaskGraph::new();
//! let compile = g.add_task("compile");
//! let test = g.add_task("test");
//! let package = g.add_task("package");
//! g.add_dependency(test, compile).unwrap();
//! g.add_dependency(package, compile).unwrap();
//!
//! assert_eq!(g.execution_order(), vec![compile, test, package]);
//! assert_eq!(g.dependents(compile), vec![test, package]);
//! assert_eq!(g.prerequisites(test), vec![compile]);
//! assert!(g.add_dependency(compile, package).is_err());
//! ```

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::error::Error;
use std::fmt;

/// A handle to a task in a [`TaskGraph`].
///
/// Handles are cheap to copy and compare. A handle is only meaningful for
/// the graph that created it; passing it to a different graph is a logic
/// error and may panic or refer to an unrelated task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskId(u32);

impl TaskId {
    fn index(self) -> usize {
        self.0 as usize
    }
}

/// Returned when [`TaskGraph::add_dependency`] would create a cycle.
///
/// The graph is left unchanged when this error is returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleError {
    /// The task that was to gain a prerequisite.
    pub task: TaskId,
    /// The prerequisite that was rejected.
    pub prerequisite: TaskId,
    /// The existing chain of dependencies that makes the edge cyclic,
    /// starting at `prerequisite` and ending at `task`, where each element
    /// depends on the next. For a self-dependency this is just `[task]`.
    pub path: Vec<TaskId>,
}

impl fmt::Display for CycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.task == self.prerequisite {
            write!(f, "task {:?} cannot depend on itself", self.task)
        } else {
            write!(
                f,
                "making task {:?} depend on {:?} would create a cycle",
                self.task, self.prerequisite
            )
        }
    }
}

impl Error for CycleError {}

#[derive(Debug, Clone)]
struct Task {
    name: String,
    /// Tasks this task depends on, in the order the dependencies were added.
    prerequisites: Vec<TaskId>,
    /// Tasks that depend on this task, in the order the dependencies were added.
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
    ///
    /// # Panics
    ///
    /// Panics if the graph already holds `u32::MAX` tasks.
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
    /// Adding a dependency that already exists is a no-op and succeeds.
    ///
    /// # Errors
    ///
    /// Returns [`CycleError`] if the dependency would create a cycle,
    /// including when `task == prerequisite`. The graph is unchanged.
    ///
    /// # Panics
    ///
    /// Panics if either handle does not belong to this graph.
    pub fn add_dependency(&mut self, task: TaskId, prerequisite: TaskId) -> Result<(), CycleError> {
        self.check(task);
        self.check(prerequisite);

        if self.tasks[task.index()]
            .prerequisites
            .contains(&prerequisite)
        {
            return Ok(());
        }
        if let Some(path) = self.prerequisite_path(prerequisite, task) {
            return Err(CycleError {
                task,
                prerequisite,
                path,
            });
        }

        self.tasks[task.index()].prerequisites.push(prerequisite);
        self.tasks[prerequisite.index()].dependents.push(task);
        Ok(())
    }

    /// Returns every task, ordered so that each task comes after all of its
    /// prerequisites. Among tasks that become ready at the same time, the
    /// one added earlier comes first.
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut remaining: Vec<usize> = self.tasks.iter().map(|t| t.prerequisites.len()).collect();
        let mut ready: BinaryHeap<Reverse<TaskId>> = self
            .ids()
            .filter(|id| remaining[id.index()] == 0)
            .map(Reverse)
            .collect();

        let mut order = Vec::with_capacity(self.tasks.len());
        while let Some(Reverse(id)) = ready.pop() {
            order.push(id);
            for &dep in &self.tasks[id.index()].dependents {
                let r = &mut remaining[dep.index()];
                *r -= 1;
                if *r == 0 {
                    ready.push(Reverse(dep));
                }
            }
        }
        debug_assert_eq!(order.len(), self.tasks.len(), "graph contains a cycle");
        order
    }

    /// Returns the name of a task.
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

    /// Returns `true` if the graph has no tasks.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// Iterates over all task handles in the order they were added.
    pub fn ids(&self) -> impl Iterator<Item = TaskId> + '_ {
        (0..self.tasks.len() as u32).map(TaskId)
    }

    fn task(&self, id: TaskId) -> &Task {
        self.check(id);
        &self.tasks[id.index()]
    }

    fn check(&self, id: TaskId) {
        assert!(
            id.index() < self.tasks.len(),
            "{id:?} does not belong to this graph"
        );
    }

    /// If `to` is reachable from `from` by following prerequisite edges,
    /// returns the path `[from, ..., to]`.
    fn prerequisite_path(&self, from: TaskId, to: TaskId) -> Option<Vec<TaskId>> {
        // Iterative DFS recording the parent of each visited node.
        let mut parent: Vec<Option<TaskId>> = vec![None; self.tasks.len()];
        let mut visited = vec![false; self.tasks.len()];
        let mut stack = vec![from];
        visited[from.index()] = true;

        while let Some(id) = stack.pop() {
            if id == to {
                let mut path = vec![to];
                let mut cur = to;
                while let Some(p) = parent[cur.index()] {
                    path.push(p);
                    cur = p;
                }
                path.reverse();
                return Some(path);
            }
            for &next in &self.tasks[id.index()].prerequisites {
                if !visited[next.index()] {
                    visited[next.index()] = true;
                    parent[next.index()] = Some(id);
                    stack.push(next);
                }
            }
        }
        None
    }
}
