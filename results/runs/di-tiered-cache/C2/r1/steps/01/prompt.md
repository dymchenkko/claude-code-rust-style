This crate is a library. `src/store.rs` (don't change it) defines a `Store` trait for byte
key-value stores and an in-memory `MemoryStore`. Users bring their own stores too, for example
a disk store or a remote one.

Add a `TieredCache` that combines a fast primary store with a slower fallback store:

- `TieredCache::new(primary, fallback)` takes ownership of both. They are often different
  types (for example a `MemoryStore` in front of a disk store).
- `get(&mut self, key) -> Option<Vec<u8>>` checks the primary first, then the fallback. A value
  found only in the fallback is copied into the primary.
- `put(&mut self, key, value: Vec<u8>)` writes to both stores.
- `delete(&mut self, key)` removes the key from both stores.

Keys are strings. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
