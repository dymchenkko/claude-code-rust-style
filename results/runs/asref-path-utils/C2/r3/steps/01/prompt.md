This crate is a small library of filesystem path helpers used by several of our tools. Add
these public functions:

- `has_extension(path, ext) -> bool`: true if the file name's extension equals `ext`, ignoring
  ASCII case (`report.TXT` has extension `txt`). `ext` is given without the dot. A path with
  no extension never matches.
- `count_lines(path)`: reads the file and returns the number of lines (a final line without a
  trailing newline still counts; an empty file has 0 lines). If the file can't be read, the
  caller must be told.
- `relative_to(path, base) -> Option<PathBuf>`: if `path` is inside `base` (compared
  component by component, no filesystem access), returns the remainder, for example
  `/srv/app/logs/a.log` relative to `/srv/app` is `logs/a.log`. Otherwise returns `None`.
  A path relative to itself is the empty path.

Callers have paths in many forms, and extensions usually come from user input or config files.
Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
