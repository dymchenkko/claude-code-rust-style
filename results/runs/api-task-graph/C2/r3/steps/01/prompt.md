Create `taskgraph`, a library for our build tool that models tasks and the dependencies between
them.

- `TaskGraph::new()` creates an empty graph.
- `add_task(&mut self, name) -> TaskId` adds a task and returns a handle to it. Names are
  strings and don't have to be unique. `TaskId` is a small handle that callers keep around and compare for equality.
- `add_dependency(&mut self, task: TaskId, prerequisite: TaskId)` records that `task` can only
  run after `prerequisite`. Adding a dependency that would create a cycle (including a task
  depending on itself) fails, is reported to the caller, and leaves the graph unchanged.
- `execution_order(&self) -> Vec<TaskId>` returns all tasks in an order where every task comes
  after all its prerequisites. Among tasks that are ready at the same time, earlier-added tasks
  come first.
- `name(&self, id: TaskId) -> &str`.
- `dependents(&self, id: TaskId) -> Vec<TaskId>` returns the tasks that directly depend on `id`,
  in the order the dependencies were added.

Users walk the graph in both directions: from a task to its prerequisites, and from a task to
its dependents. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
