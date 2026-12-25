Step 3: the command-line tool.

Add a binary named `logsum`:

```
logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...
```

- `--min-level` only counts records at that level or more severe. LEVEL is written like in
  the logs (`WARN`) and case-insensitively (`warn`).
- `--target` only counts records whose target starts with PREFIX.
- Malformed lines are always counted, whatever the filters.
- Output, for the records that pass the filters, in exactly this form:

  ```
  total: 7
  malformed: 1
  trace: 0
  debug: 1
  info: 3
  warn: 1
  error: 2
  ```

  With `--json`, print a single line instead:
  `{"total":7,"malformed":1,"trace":0,"debug":1,"info":3,"warn":1,"error":2}`.
- For bad usage (no files, unknown flag, flag missing its value, unknown level), print a short
  usage message to stderr and exit with code 2.

Don't add dependencies for argument parsing. Include tests.
