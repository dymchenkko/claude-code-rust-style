This crate is a library shared by several services. It defines `Settings` in `src/lib.rs`.
Services now need to load settings from JSON files and write them back. Use the `serde` and
`serde_json` crates (add them as dependencies).

- `Settings::from_json(text)` parses a JSON object with exactly these fields:
  `service_name` (string), `port` (integer 1 to 65535), `workers` (integer, at least 1),
  `tags` (array of strings, optional, defaults to empty). Unknown fields, missing required
  fields, wrong types, out-of-range numbers and malformed JSON are all errors that must be
  reported to the caller with a useful message.
- `Settings::to_json(&self) -> String` writes the settings as pretty-printed JSON that
  `from_json` reads back to an equal value.

Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
