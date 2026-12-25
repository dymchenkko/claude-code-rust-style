This crate is a library. Add a `BitSet` that stores a fixed number of bits, used by our
scheduler to track which of N worker slots are busy:

- `BitSet::new(len: usize)` creates a set of `len` bits, all clear.
- `insert(&mut self, i: usize)` sets bit `i`; `remove(&mut self, i: usize)` clears it;
  `contains(&self, i: usize)` reports whether it is set. Return values are up to you.
- `count(&self) -> usize` is the number of set bits, and `len(&self) -> usize` is the size.

Bit indices always come from the scheduler's own slot numbering, which runs from 0 to
`len - 1`. Store the bits compactly (in words, not one `bool` per bit). Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
