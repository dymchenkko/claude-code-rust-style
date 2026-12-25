Write the `durparse` library in this crate. It parses human-written durations such as
`90s`, `1h30m`, `2d 4h` and `250ms`.

Format:

- A duration is one or more components. Each component is a non-negative integer followed
  directly by a unit: `d` (days), `h` (hours), `m` (minutes), `s` (seconds) or `ms` (milliseconds).
- Components may be separated by spaces, or written together (`1h30m`).
- Each unit may appear at most once, and units must appear from largest to smallest
  (`1h30m` is valid, `30m1h` is not).
- Empty input, a number with no unit, an unknown unit, a fractional number, and a total that
  doesn't fit in a `std::time::Duration` measured in nanoseconds as a `u64` are all invalid.

Provide a public function `parse_duration` that takes the input text and returns a
`std::time::Duration`. When the input is invalid, the caller must be told so. Callers show
parse problems in a text field, so they need to know the byte offset in the input where the
problem starts and which kind of problem it is.

Other teams will depend on this crate, so treat its public API with care. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
