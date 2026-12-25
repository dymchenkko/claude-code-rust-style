Step 3: atomic batches.

Add a `Batch` that collects changes and applies them together:

- `Batch::new()`, `put(&mut self, key, value: Vec<u8>)` and `remove(&mut self, key)`.
- `Store::apply(&mut self, batch: Batch)` applies all changes in order, or none of them.
  Removing a key that has no live value makes the whole batch fail. The caller must be told
  which key it was, and the store must be left unchanged.

Include tests.
