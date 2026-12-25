We're building `kvlite`, an embeddable key-value store library, in several steps. Other teams
will embed it in their services. This is step 1.

`src/clock.rs` (don't change it) provides a `Clock` trait with `SystemClock` and a `ManualClock`
for tests. Add a `Store`:

- `Store::new(clock)` takes any clock by value.
- Keys are strings and values are `Vec<u8>`.
- `set(&mut self, key, value)` stores a value that never expires.
  `set_with_ttl(&mut self, key, value, ttl: std::time::Duration)` stores one that expires
  `ttl` after it was set. Setting a key again replaces both its value and its expiry.
- `get(&self, key) -> Option<Vec<u8>>` returns the value unless it's missing or expired.
- `delete(&mut self, key) -> bool` returns whether a live value was removed.
- `len(&self) -> usize` counts live (unexpired) keys.

Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
