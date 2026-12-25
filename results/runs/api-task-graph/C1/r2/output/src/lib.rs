//! Task dependency graphs for the build tool.
//!
//! A [`TaskGraph`] holds a set of named tasks and the dependencies between
//! them. The graph is always acyclic: [`TaskGraph::add_dependency`] rejects
//! any edge that would introduce a cycle, so [`TaskGraph::execution_order`]
//! can always produce a complete ordering.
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
/// graph that created it; passing it to a different graph may refer to an
/// unrelated task or cause a panic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(u32);

impl TaskId {
    fn index(self) -> usize {
        self.0 as usize
    }
}

/// The error returned when adding a dependency would create a cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CycleError {
    /// The task that was to gain a prerequisite.
    pub task: TaskId,
    /// The prerequisite that was rejected.
    pub prerequisite: TaskId,
}

impl fmt::Display for CycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.task == self.prerequisite {
            write!(f, "task {:?} cannot depend on itself", self.task)
        } else {
            write!(
                f,
                "making task {:?} depend on task {:?} would create a cycle",
                self.task, self.prerequisite
            )
        }
    }
}

impl Error for CycleError {}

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

    /// Returns the number of tasks in the graph.
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// Returns `true` if the graph contains no tasks.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// Adds a task with the given name and returns its handle.
    ///
    /// Names need not be unique; each call creates a distinct task.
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
    /// including when `task == prerequisite`. The graph is left unchanged.
    ///
    /// # Panics
    ///
    /// Panics if either handle does not belong to this graph.
    pub fn add_dependency(&mut self, task: TaskId, prerequisite: TaskId) -> Result<(), CycleError> {
        self.check(task);
        self.check(prerequisite);
        if self.depends_on(prerequisite, task) {
            return Err(CycleError { task, prerequisite });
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

    /// Returns every task in an order where each task comes after all of its
    /// prerequisites.
    ///
    /// Among tasks that are ready at the same time, earlier-added tasks come
    /// first.
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut remaining: Vec<usize> = self.tasks.iter().map(|t| t.prerequisites.len()).collect();
        // Min-heap on TaskId, which orders tasks by insertion.
        let mut ready: BinaryHeap<Reverse<TaskId>> = (0..self.tasks.len())
            .filter(|&i| remaining[i] == 0)
            .map(|i| Reverse(TaskId(i as u32)))
            .collect();
        let mut order = Vec::with_capacity(self.tasks.len());
        while let Some(Reverse(id)) = ready.pop() {
            order.push(id);
            for &dependent in &self.tasks[id.index()].dependents {
                let count = &mut remaining[dependent.index()];
                *count -= 1;
                if *count == 0 {
                    ready.push(Reverse(dependent));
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

    /// Returns `true` if `task` is `target` or transitively depends on it.
    fn depends_on(&self, task: TaskId, target: TaskId) -> bool {
        let mut visited = vec![false; self.tasks.len()];
        let mut stack = vec![task];
        while let Some(current) = stack.pop() {
            if current == target {
                return true;
            }
            if std::mem::replace(&mut visited[current.index()], true) {
                continue;
            }
            stack.extend(&self.tasks[current.index()].prerequisites);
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
            "{id:?} does not belong to this graph"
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
        let ids: Vec<_> = ["c", "a", "b"].iter().map(|n| graph.add_task(*n)).collect();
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
        // c depends on b and d depends on a. b and a start ready; once b runs,
        // c (added before a) jumps ahead of a.
        let mut graph = TaskGraph::new();
        let d = graph.add_task("d");
        let c = graph.add_task("c");
        let b = graph.add_task("b");
        let a = graph.add_task("a");
        graph.add_dependency(d, a).unwrap();
        graph.add_dependency(c, b).unwrap();
        assert_eq!(graph.execution_order(), vec![b, c, a, d]);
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
        graph.add_dependency(bottom, right).unwrap();
        graph.add_dependency(bottom, left).unwrap();
        assert_eq!(graph.execution_order(), vec![top, left, right, bottom]);
    }

    #[test]
    fn dependents_in_dependency_insertion_order() {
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
    fn prerequisites_in_dependency_insertion_order() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        let target = graph.add_task("target");
        graph.add_dependency(target, b).unwrap();
        graph.add_dependency(target, a).unwrap();
        assert_eq!(graph.prerequisites(target), vec![b, a]);
        assert!(graph.prerequisites(a).is_empty());
    }

    #[test]
    fn self_dependency_is_rejected() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let err = graph.add_dependency(a, a).unwrap_err();
        assert_eq!(
            err,
            CycleError {
                task: a,
                prerequisite: a
            }
        );
        assert!(err.to_string().contains("itself"));
        assert!(graph.prerequisites(a).is_empty());
        assert!(graph.dependents(a).is_empty());
    }

    #[test]
    fn direct_cycle_is_rejected_and_graph_unchanged() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        graph.add_dependency(b, a).unwrap();
        assert_eq!(
            graph.add_dependency(a, b),
            Err(CycleError {
                task: a,
                prerequisite: b
            })
        );
        assert!(graph.prerequisites(a).is_empty());
        assert_eq!(graph.dependents(b), Vec::<TaskId>::new());
        assert_eq!(graph.execution_order(), vec![a, b]);
    }

    #[test]
    fn transitive_cycle_is_rejected() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        let c = graph.add_task("c");
        graph.add_dependency(b, a).unwrap();
        graph.add_dependency(c, b).unwrap();
        assert!(graph.add_dependency(a, c).is_err());
        assert_eq!(graph.execution_order(), vec![a, b, c]);
        assert!(graph.dependents(c).is_empty());
    }

    #[test]
    fn non_cyclic_cross_edge_is_allowed() {
        let mut graph = TaskGraph::new();
        let a = graph.add_task("a");
        let b = graph.add_task("b");
        let c = graph.add_task("c");
        graph.add_dependency(b, a).unwrap();
        graph.add_dependency(c, b).unwrap();
        graph.add_dependency(c, a).unwrap();
        assert_eq!(graph.prerequisites(c), vec![b, a]);
        assert_eq!(graph.execution_order(), vec![a, b, c]);
    }

    #[test]
    fn duplicate_dependency_is_recorded_once() {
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
    fn execution_order_respects_every_edge() {
        // Pseudo-random graph: edges only from higher to lower index, so it is
        // acyclic; the order must still place every prerequisite first.
        let mut graph = TaskGraph::new();
        let ids: Vec<_> = (0..50).map(|i| graph.add_task(format!("t{i}"))).collect();
        let mut seed: u32 = 12345;
        for i in 1..ids.len() {
            for j in 0..i {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                if seed.is_multiple_of(7) {
                    graph.add_dependency(ids[j], ids[i]).unwrap();
                }
            }
        }
        let order = graph.execution_order();
        assert_eq!(order.len(), ids.len());
        let mut position = vec![0; ids.len()];
        for (pos, id) in order.iter().enumerate() {
            position[id.index()] = pos;
        }
        for &id in &ids {
            for prerequisite in graph.prerequisites(id) {
                assert!(position[prerequisite.index()] < position[id.index()]);
            }
        }
    }

    #[test]
    #[should_panic(expected = "does not belong to this graph")]
    fn foreign_id_panics() {
        let mut other = TaskGraph::new();
        other.add_task("a");
        let foreign = other.add_task("b");
        let mut graph = TaskGraph::new();
        graph.add_task("only");
        graph.name(foreign);
    }
}
