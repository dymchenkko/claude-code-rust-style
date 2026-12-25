We're building `logsum`, a command-line tool that summarizes application log files, in several
steps. It's an internal tool for our operations team, with the logic in the library part of the
crate and a thin binary on top. This is step 1.

Log lines look like this:

```
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
```

That is: a timestamp (any token with no spaces), one space, a level (`TRACE`, `DEBUG`, `INFO`,
`WARN` or `ERROR`, uppercase), one space, a target (no spaces) followed directly by `:`, one
space, and the message (the rest of the line, possibly empty).

In the library, add a `Level` enum with variants `Trace`, `Debug`, `Info`, `Warn` and `Error`,
ordered from least to most severe, and a public function `parse_line(line)` that returns a
record holding the timestamp, level, target and message. A line that doesn't match the format
must be reported as malformed, with the reason.

Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
