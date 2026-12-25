This crate is a library. Add a `RingBuffer<T>` with a fixed capacity, used to keep the
most recent N items (for example the last 100 log lines):

- `RingBuffer::new(capacity: usize)`. Callers choose the capacity from constants in their own
  code; a capacity of 0 makes no sense for this type and is never meaningful.
- `push(&mut self, value: T)` appends a value. When the buffer is full, the oldest value is
  dropped to make room.
- `pop(&mut self) -> Option<T>` removes and returns the oldest value.
- `len(&self) -> usize`, `is_empty(&self) -> bool`, and `capacity(&self) -> usize`.

Other teams will depend on this crate. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
