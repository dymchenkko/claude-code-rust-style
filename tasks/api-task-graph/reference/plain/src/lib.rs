//! Task dependency graphs for the build tool.

use std::fmt;

/// A handle to a task in a [`TaskGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskId(usize);

#[derive(Debug, Clone)]
struct Task {
    name: String,
    prerequisites: Vec<usize>,
    dependents: Vec<usize>,
}

/// Adding a dependency would create a cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CycleError {
    task: TaskId,
    prerequisite: TaskId,
}

impl CycleError {
    /// The task that was to gain a prerequisite.
    pub fn task(&self) -> TaskId {
        self.task
    }

    /// The prerequisite that would close the cycle.
    pub fn prerequisite(&self) -> TaskId {
        self.prerequisite
    }
}

impl fmt::Display for CycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task {} depending on task {} would create a cycle", self.task.0, self.prerequisite.0)
    }
}

impl std::error::Error for CycleError {}

/// Tasks and their dependencies, stored in an index-based arena.
#[derive(Debug, Clone, Default)]
pub struct TaskGraph {
    tasks: Vec<Task>,
}

impl TaskGraph {
    /// Creates an empty graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a task.
    pub fn add_task(&mut self, name: &str) -> TaskId {
        self.tasks.push(Task { name: name.to_string(), prerequisites: Vec::new(), dependents: Vec::new() });
        TaskId(self.tasks.len() - 1)
    }

    /// Records that `task` runs after `prerequisite`.
    ///
    /// # Errors
    ///
    /// Returns [`CycleError`] if this would create a cycle; the graph is unchanged.
    ///
    /// # Panics
    ///
    /// Panics if either id belongs to a different graph.
    pub fn add_dependency(&mut self, task: TaskId, prerequisite: TaskId) -> Result<(), CycleError> {
        assert!(task.0 < self.tasks.len() && prerequisite.0 < self.tasks.len(), "TaskId from another graph");
        if task == prerequisite || self.reaches(task.0, prerequisite.0) {
            return Err(CycleError { task, prerequisite });
        }
        self.tasks[task.0].prerequisites.push(prerequisite.0);
        self.tasks[prerequisite.0].dependents.push(task.0);
        Ok(())
    }

    /// True if `to` is reachable from `from` by following dependents.
    fn reaches(&self, from: usize, to: usize) -> bool {
        let mut stack = vec![from];
        let mut seen = vec![false; self.tasks.len()];
        while let Some(node) = stack.pop() {
            if node == to {
                return true;
            }
            if !std::mem::replace(&mut seen[node], true) {
                stack.extend(&self.tasks[node].dependents);
            }
        }
        false
    }

    /// All tasks, each after its prerequisites; ties broken by insertion order.
    pub fn execution_order(&self) -> Vec<TaskId> {
        let mut remaining: Vec<usize> = self.tasks.iter().map(|t| t.prerequisites.len()).collect();
        let mut ready = std::collections::BTreeSet::new();
        ready.extend((0..self.tasks.len()).filter(|&i| remaining[i] == 0));
        let mut order = Vec::with_capacity(self.tasks.len());
        while let Some(next) = ready.pop_first() {
            order.push(TaskId(next));
            for &dependent in &self.tasks[next].dependents {
                remaining[dependent] -= 1;
                if remaining[dependent] == 0 {
                    ready.insert(dependent);
                }
            }
        }
        order
    }

    /// The task's name.
    pub fn name(&self, id: TaskId) -> &str {
        &self.tasks[id.0].name
    }

    /// Tasks that directly depend on `id`, in the order the dependencies were added.
    pub fn dependents(&self, id: TaskId) -> Vec<TaskId> {
        self.tasks[id.0].dependents.iter().map(|&i| TaskId(i)).collect()
    }
}
