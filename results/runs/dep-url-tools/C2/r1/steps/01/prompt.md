This crate is a library of URL helpers for our crawler. Use the `url` crate (add it as a
dependency) and add these public functions. Results are returned as `String`s.

- `normalize(input)`: parses an absolute URL and returns its canonical form, with lowercase
  scheme and host, default ports removed, and `.`/`..` path segments resolved. For example
  `HTTP://Example.COM:80/a/./b/../c` becomes `http://example.com/a/c`.
- `join(base, reference)`: resolves a possibly relative reference against an absolute base
  URL, the way a browser does (`https://a.com/x/y` joined with `../z` is `https://a.com/z`).
- `same_origin(a, b) -> bool`: true if both URLs have the same scheme, host and port
  (with default ports counted).

Invalid URLs must be reported to the caller with the reason. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
