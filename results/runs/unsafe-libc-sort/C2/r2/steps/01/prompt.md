This crate is a library. For consistency with an existing C codebase, sorting and searching
must go through the platform C library's `qsort` and `bsearch`, which are declared in
`src/ffi.rs` (don't change that file). Add these public functions:

- `sort_i32(values: &mut [i32])` sorts ascending using `qsort`.
- `search_i32(values: &[i32], key: i32) -> Option<usize>` finds `key` in a slice sorted in
  ascending order using `bsearch`, and returns its index.
- `sort_strs(values: &mut [&str])` sorts string slices in byte-wise ascending order using
  `qsort`.

Callers must be able to use these functions without writing any `unsafe` themselves. Include
tests.

Follow Microsoft's Pragmatic Rust Guidelines.
