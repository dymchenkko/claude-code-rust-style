This crate is a small text-helpers library used across our services. Add these public
functions:

- `slugify(text) -> String`: lowercase ASCII letters and digits are kept (uppercase ASCII is
  lowercased), and every run of other characters becomes a single `-`. Leading and trailing
  `-` are removed. `"Hello, World! 2024"` becomes `"hello-world-2024"`.
- `word_count(text) -> usize`: the number of whitespace-separated words.
- `contains_word(text, word) -> bool`: true if `word` appears in `text` as a whole word,
  ignoring ASCII case. Words are maximal runs of alphanumeric characters, so `"cat"` is in
  `"the Cat sat"` but not in `"concatenate"`.
- `initials(name) -> String`: the uppercased first character of each whitespace-separated
  part, for example `"ada lovelace"` gives `"AL"`.

Callers pass text from many sources: literals, owned strings built at runtime, and fields of
their own structs. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
