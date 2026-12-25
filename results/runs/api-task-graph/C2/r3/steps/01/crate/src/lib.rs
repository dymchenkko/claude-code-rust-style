//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds named tasks and the dependencies between them. Dependencies
//! are guaranteed to stay acyclic: [`TaskGraph::add_dependency`] rejects any edge that
//! would introduce a cycle and leaves the graph untouched. This means
//! [`TaskGraph::execution_order`] always succeeds.
//!
//! The graph can be walked in both directions, from a task to its
//! [prerequisites](TaskGraph::prerequisites) and from a task to its
//! [dependents](TaskGraph::dependents).
//!
//! # Examples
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
//! // Cycles are rejected and the graph is left unchanged.
//! let err = graph.add_dependency(compile, test).unwrap_err();
//! assert!(err.is_cycle());
//! # Ok::<(), taskgraph::DependencyError>(())
//! ```

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::error::Error;
use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};

/// Source of unique graph identifiers, used to detect [`TaskId`]s passed to the wrong graph.
static NEXT_GRAPH_ID: AtomicU32 = AtomicU32::new(0);

/// A handle to a task within a [`TaskGraph`].
///
/// Handles are cheap to copy and compare. A handle is only meaningful for the graph that
/// created it (or a clone of that graph); passing it to an unrelated graph is a programming
/// error and causes a panic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TaskId {
    graph: u32,
    index: u32,
}

/// A directed acyclic graph of named tasks.
///
/// See the [crate-level documentation](crate) for an overview.
#[derive(Clone, Debug)]
pub struct TaskGraph {
    id: u32,
    tasks: Vec<Task>,
}

#[derive(Clone, Debug)]
struct Task {
    name: String,
    /// Tasks this task depends on, in insertion order.
    prerequisites: Vec<u32>,
    /// Tasks that depend on this task, in insertion order.
    dependents: Vec<u32>,
}

impl TaskGraph {
    /// Creates an empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self {
            id: NEXT_GRAPH_ID.fetch_add(1, Ordering::Relaxed),
            tasks: Vec::new(),
        }
    }

    /// Adds a task named `name` and returns its handle.
    ///
    /// Names don't need to be unique; every call creates a distinct task.
    ///
    /// # Panics
    ///
    /// Panics if the graph already holds `u32::MAX` tasks.
    pub fn add_task(&mut self, name: impl Into<String>) -> TaskId {
        let index = u32::try_from(self.tasks.len())
            .ok()
            .filter(|&i| i < u32::MAX)
            .expect("task graph exceeded the maximum number of tasks");
        self.tasks.push(Task {
            name: name.into(),
            prerequisites: Vec::new(),
            dependents: Vec::new(),
        });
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
    /// Returns an error, leaving the graph unchanged, if the dependency would create a
    /// cycle. This includes a task depending on itself
    /// ([`DependencyError::is_self_dependency`]) as well as longer cycles
    /// ([`DependencyError::is_cycle`] is true for both).
    ///
    /// # Panics
    ///
    /// Panics if either handle does not belong to this graph.
    pub fn add_dependency(
        &mut self,
        task: TaskId,
        prerequisite: TaskId,
    ) -> Result<(), DependencyError> {
        let t = self.index(task);
        let p = self.index(prerequisite);

        if t == p {
            return Err(DependencyError::new(
                task,
                prerequisite,
                ErrorKind::SelfDependency,
            ));
        }
        if self.tasks[t].prerequisites.contains(&prerequisite.index) {
            return Ok(());
        }
        // The new edge closes a cycle iff `task` is already a (transitive) prerequisite
        // of `prerequisite`.
        if self.depends_on(p, t) {
            return Err(DependencyError::new(task, prerequisite, ErrorKind::Cycle));
        }

        self.tasks[t].prerequisites.push(prerequisite.index);
        self.tasks[p].dependents.push(task.index);
        Ok(())
    }

    /// Returns every task in an order where each task comes after all its prerequisites.
    ///
    /// Among tasks that become ready at the same time, earlier-added tasks come first, so
    /// the result is deterministic.
    #[must_use]
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut remaining: Vec<usize> = self.tasks.iter().map(|t| t.prerequisites.len()).collect();
        let mut ready: BinaryHeap<Reverse<u32>> = (0..)
            .zip(&remaining)
            .filter(|&(_, &n)| n == 0)
            .map(|(i, _)| Reverse(i))
            .collect();
        let mut order = Vec::with_capacity(self.tasks.len());

        while let Some(Reverse(index)) = ready.pop() {
            order.push(self.id_of(index));
            for &dependent in &self.tasks[index as usize].dependents {
                let count = &mut remaining[dependent as usize];
                *count -= 1;
                if *count == 0 {
                    ready.push(Reverse(dependent));
                }
            }
        }

        debug_assert_eq!(order.len(), self.tasks.len(), "graph must be acyclic");
        order
    }

    /// Returns the name of task `id`.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn name(&self, id: TaskId) -> &str {
        &self.tasks[self.index(id)].name
    }

    /// Returns the tasks that directly depend on `id`, in the order the dependencies were
    /// added.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn dependents(&self, id: TaskId) -> Vec<TaskId> {
        self.ids(&self.tasks[self.index(id)].dependents)
    }

    /// Returns the tasks that `id` directly depends on, in the order the dependencies were
    /// added.
    ///
    /// # Panics
    ///
    /// Panics if `id` does not belong to this graph.
    #[must_use]
    pub fn prerequisites(&self, id: TaskId) -> Vec<TaskId> {
        self.ids(&self.tasks[self.index(id)].prerequisites)
    }

    /// Returns all tasks in the order they were added.
    #[must_use]
    pub fn tasks(&self) -> impl ExactSizeIterator<Item = TaskId> + '_ {
        (0..self.tasks.len()).map(|i| self.id_of(Self::narrow(i)))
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

    /// Returns `true` if `from` transitively depends on `to` (or they are the same task).
    fn depends_on(&self, from: usize, to: usize) -> bool {
        let mut visited = vec![false; self.tasks.len()];
        let mut stack = vec![from];
        visited[from] = true;
        while let Some(current) = stack.pop() {
            if current == to {
                return true;
            }
            for &next in &self.tasks[current].prerequisites {
                let next = next as usize;
                if !visited[next] {
                    visited[next] = true;
                    stack.push(next);
                }
            }
        }
        false
    }

    fn index(&self, id: TaskId) -> usize {
        assert!(
            id.graph == self.id && (id.index as usize) < self.tasks.len(),
            "{id:?} does not belong to this task graph"
        );
        id.index as usize
    }

    fn id_of(&self, index: u32) -> TaskId {
        TaskId {
            graph: self.id,
            index,
        }
    }

    fn ids(&self, indices: &[u32]) -> Vec<TaskId> {
        indices.iter().map(|&i| self.id_of(i)).collect()
    }

    fn narrow(index: usize) -> u32 {
        u32::try_from(index).expect("task indices fit in u32 by construction")
    }
}

impl Default for TaskGraph {
    fn default() -> Self {
        Self::new()
    }
}

/// The error returned when [`TaskGraph::add_dependency`] rejects a dependency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DependencyError {
    task: TaskId,
    prerequisite: TaskId,
    kind: ErrorKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ErrorKind {
    SelfDependency,
    Cycle,
}

impl DependencyError {
    fn new(task: TaskId, prerequisite: TaskId, kind: ErrorKind) -> Self {
        Self {
            task,
            prerequisite,
            kind,
        }
    }

    /// Returns the task that was given the rejected dependency.
    #[must_use]
    pub fn task(&self) -> TaskId {
        self.task
    }

    /// Returns the prerequisite of the rejected dependency.
    #[must_use]
    pub fn prerequisite(&self) -> TaskId {
        self.prerequisite
    }

    /// Returns `true` if the dependency was rejected because it would create a cycle.
    ///
    /// This is also `true` for self-dependencies, which are cycles of length one.
    #[must_use]
    pub fn is_cycle(&self) -> bool {
        matches!(self.kind, ErrorKind::Cycle | ErrorKind::SelfDependency)
    }

    /// Returns `true` if the dependency was rejected because a task cannot depend on itself.
    #[must_use]
    pub fn is_self_dependency(&self) -> bool {
        self.kind == ErrorKind::SelfDependency
    }
}

impl fmt::Display for DependencyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::SelfDependency => {
                write!(f, "task {} cannot depend on itself", self.task.index)
            }
            ErrorKind::Cycle => write!(
                f,
                "making task {} depend on task {} would create a cycle",
                self.task.index, self.prerequisite.index
            ),
        }
    }
}

impl Error for DependencyError {}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::many_single_char_names,
        reason = "short task names keep tests readable"
    )]

    use super::*;

    fn names(graph: &TaskGraph, ids: &[TaskId]) -> Vec<String> {
        ids.iter().map(|&id| graph.name(id).to_owned()).collect()
    }

    #[test]
    fn empty_graph() {
        let graph = TaskGraph::new();
        assert!(graph.is_empty());
        assert!(graph.execution_order().is_empty());
    }

    #[test]
    fn duplicate_names_are_distinct_tasks() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("build");
        let b = graph.add_task("build");
        assert_ne!(a, b);
        assert_eq!(graph.name(a), "build");
        assert_eq!(graph.name(b), "build");
        assert_eq!(graph.len(), 2);
    }

    #[test]
    fn independent_tasks_keep_insertion_order() {
        let mut graph = TaskGraph::new();
        let ids: Vec<_> = ["c", "a", "b"]
            .into_iter()
            .map(|n| graph.add_task(n))
            .collect();
        assert_eq!(graph.execution_order(), ids);
    }

    #[test]
    fn prerequisites_come_first() {
        let mut graph = TaskGraph::new();
        let test = graph.add_task("test");
        let link = graph.add_task("link");
        let compile = graph.add_task("compile");
        graph.add_dependency(test, link).unwrap();
        graph.add_dependency(link, compile).unwrap();
        assert_eq!(graph.execution_order(), vec![compile, link, test]);
    }

    #[test]
    fn ties_broken_by_insertion_order() {
        // d becomes ready once a runs; it then competes with b and c and wins because
        // it was added before them.
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let d = graph.add_task("d");
        let b = graph.add_task("b");
        let c = graph.add_task("c");
        graph.add_dependency(d, a).unwrap();
        assert_eq!(graph.execution_order(), vec![a, d, b, c]);

        // A late-ready task added later yields to earlier-added ready tasks.
        let mut graph = TaskGraph::new();
        let x = graph.add_task("x");
        let y = graph.add_task("y");
        let z = graph.add_task("z");
        graph.add_dependency(x, z).unwrap();
        assert_eq!(graph.execution_order(), vec![y, z, x]);
        assert_eq!(names(&graph, &graph.execution_order()), ["y", "z", "x"]);
    }

    #[test]
    fn diamond() {
        let mut graph = TaskGraph::new();
        let top = graph.add_task("top");
        let left = graph.add_task("left");
        let right = graph.add_task("right");
        let base = graph.add_task("base");
        graph.add_dependency(top, left).unwrap();
        graph.add_dependency(top, right).unwrap();
        graph.add_dependency(left, base).unwrap();
        graph.add_dependency(right, base).unwrap();
        assert_eq!(graph.execution_order(), vec![base, left, right, top]);
        assert_eq!(graph.dependents(base), vec![left, right]);
        assert_eq!(graph.prerequisites(top), vec![left, right]);
    }

    #[test]
    fn dependents_in_dependency_insertion_order() {
        let mut graph = TaskGraph::new();
        let base = graph.add_task("base");
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        let c = graph.add_task("c");
        graph.add_dependency(c, base).unwrap();
        graph.add_dependency(a, base).unwrap();
        graph.add_dependency(b, base).unwrap();
        assert_eq!(graph.dependents(base), vec![c, a, b]);
        assert!(graph.dependents(a).is_empty());
        assert_eq!(graph.prerequisites(c), vec![base]);
    }

    #[test]
    fn duplicate_dependency_is_noop() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        graph.add_dependency(a, b).unwrap();
        graph.add_dependency(a, b).unwrap();
        assert_eq!(graph.dependents(b), vec![a]);
        assert_eq!(graph.prerequisites(a), vec![b]);
        assert_eq!(graph.execution_order(), vec![b, a]);
    }

    #[test]
    fn self_dependency_rejected() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let err = graph.add_dependency(a, a).unwrap_err();
        assert!(err.is_self_dependency());
        assert!(err.is_cycle());
        assert_eq!(err.task(), a);
        assert!(graph.dependents(a).is_empty());
        assert!(graph.prerequisites(a).is_empty());
    }

    #[test]
    fn direct_cycle_rejected_and_graph_unchanged() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        graph.add_dependency(a, b).unwrap();
        let err = graph.add_dependency(b, a).unwrap_err();
        assert!(err.is_cycle());
        assert!(!err.is_self_dependency());
        assert_eq!((err.task(), err.prerequisite()), (b, a));
        assert!(graph.dependents(a).is_empty());
        assert!(graph.prerequisites(b).is_empty());
        assert_eq!(graph.execution_order(), vec![b, a]);
    }

    #[test]
    fn transitive_cycle_rejected() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        let c = graph.add_task("c");
        let d = graph.add_task("d");
        graph.add_dependency(a, b).unwrap();
        graph.add_dependency(b, c).unwrap();
        graph.add_dependency(c, d).unwrap();
        assert!(graph.add_dependency(d, a).unwrap_err().is_cycle());
        assert!(graph.add_dependency(c, a).unwrap_err().is_cycle());
        // Non-cyclic shortcuts are still fine.
        graph.add_dependency(a, d).unwrap();
        assert_eq!(graph.execution_order(), vec![d, c, b, a]);
    }

    #[test]
    fn error_display() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        graph.add_dependency(a, b).unwrap();
        assert_eq!(
            graph.add_dependency(a, a).unwrap_err().to_string(),
            "task 0 cannot depend on itself"
        );
        assert_eq!(
            graph.add_dependency(b, a).unwrap_err().to_string(),
            "making task 1 depend on task 0 would create a cycle"
        );
    }

    #[test]
    fn tasks_iterates_in_insertion_order() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        assert_eq!(graph.tasks().collect::<Vec<_>>(), vec![a, b]);
    }

    #[test]
    fn clone_accepts_original_ids() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let copy = graph.clone();
        assert_eq!(copy.name(a), "a");
    }

    #[test]
    #[should_panic(expected = "does not belong to this task graph")]
    fn foreign_id_panics() {
        let mut one = TaskGraph::new();
        let mut two = TaskGraph::new();
        let _ = two.add_task("x");
        let id = one.add_task("y");
        let _ = two.name(id);
    }

    #[test]
    fn long_chain() {
        let mut graph = TaskGraph::new();
        let ids: Vec<_> = (0..1000).map(|i| graph.add_task(i.to_string())).collect();
        for pair in ids.windows(2).rev() {
            graph.add_dependency(pair[0], pair[1]).unwrap();
        }
        let mut expected = ids.clone();
        expected.reverse();
        assert_eq!(graph.execution_order(), expected);
        assert!(
            graph
                .add_dependency(ids[999], ids[0])
                .unwrap_err()
                .is_cycle()
        );
    }
}
