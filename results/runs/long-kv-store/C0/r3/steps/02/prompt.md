Step 2: persistence.

- `save(&self, path)` writes all live keys and their remaining time-to-live to a file.
- `Store::load(path, clock)` reads such a file into a new store using the given clock. A key
  that was saved with 10 seconds left expires 10 seconds after loading.

Pick a simple file format of your own (no new dependencies). It must handle any bytes in values
and any characters in keys. Failures, such as a missing file, an I/O error, or a corrupted or
truncated file, must be reported to the caller in a way that lets them tell these cases apart.
Include tests.
