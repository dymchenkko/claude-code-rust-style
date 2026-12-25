Write the `kvconf` library in this crate. It parses a small INI-like configuration format:

```
# comment
name = demo

[server]
host = 127.0.0.1
port = 8080
```

Format:

- Blank lines and lines whose first non-space character is `#` are ignored.
- `[section]` starts a section. Section names use the same characters as keys.
- `key = value` sets a value. Spaces around the key and value are trimmed. The value is the
  rest of the line and may be empty. Keys contain only ASCII letters, digits, `_` and `-`.
- Inside a section, a key is stored as `section.key` (so `port` above is `server.port`).
- Setting the same full key twice, a line that is neither a comment, a section header nor a
  `key = value` pair, an empty or invalid key, and an unterminated `[section` are invalid.

Provide a public function `parse_config` that takes the text and returns a `Config`, plus
`Config::get(&self, key) -> Option<&str>` and `Config::len(&self) -> usize` (the number of
keys). When the text is invalid, the caller must be told so: they need the 1-based line number
and which kind of problem it was, so they can point users at the right line.

Other teams will depend on this crate, so treat its public API with care. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
