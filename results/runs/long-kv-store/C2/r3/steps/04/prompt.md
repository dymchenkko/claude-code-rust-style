Step 4: sharing.

Services embed one store and access it from many threads at once (request handlers, a
background compactor, a metrics exporter). Add a `SharedStore` that wraps a `Store`:

- `SharedStore::new(store)`.
- `get(&self, key) -> Option<Vec<u8>>`, `set(&self, key, value: Vec<u8>)` and
  `apply(&self, batch: Batch)`, with the same meaning as on `Store`.
- `hits(&self) -> u64` and `misses(&self) -> u64` count successful and unsuccessful `get`
  calls.

Include tests.
