# Tasks

Each directory `tasks/<id>/` is one benchmark task.

```
tasks/<id>/
  task.yaml      metadata: rules exercised, framing, detector config, pinned API
  prompt.md      exactly what the agent receives (plus the condition's guidance, if any)
  starter/       the crate the agent starts from (copied fresh for every run)
  tests/         hidden tests, copied into the crate's tests/ AFTER the agent finishes
  reference/     solutions used only to validate the hidden tests; never shown to the agent
    <variant>/   files overlaid on starter/ (e.g. google/, microsoft/, plain/)
```

Long multi-step tasks (`long-*`) have `steps/01.md, 02.md, ...` instead of `prompt.md`.
The harness sends them one at a time in the same agent session.

## Principles

1. **Neutral prompts.** A prompt describes what to build, never how to style it. It never names
   the rule being tested or its vocabulary (Arc, Copy, Backtrace, builder, AsRef, panic,
   prelude, macro, SAFETY, dyn, …). `scripts/validate_tasks.py` greps every prompt for these
   terms. A task can allow a term in `task.yaml` (`allowed_terms`) when it describes the domain
   rather than hinting at a style. For example, an async task has to say "async".
2. **Hidden tests check behavior, not style.** Tests only touch the API the prompt pins
   (`pinned_api` in `task.yaml`). Whatever a rule decides is left free, and tests must pass
   with both a Google-style and a Microsoft-style solution. Where a function might return
   `T`, `Result<T, E>` or `Option<T>` depending on the agent's error-handling choice, tests use
   the `v!` / `failed!` macros from `_shared/support.rs`, which accept all three.
3. **Every conflict task has two reference solutions**, `reference/google/` and
   `reference/microsoft/`. Each follows one guide, and the validator runs the hidden tests
   against both. If a test fails on either, it's biased and must be fixed. These references
   will also serve as fixtures for the checker (milestone 3).
4. **Provided files are excluded from scoring.** Fake infrastructure in the starter (a fake DB
   pool, for example) is listed under `provided_files` and is ignored by the checker, so a
   starter's own `Arc` or `unwrap` doesn't count against the agent.
5. **A Copy-able error must be possible** in the error tasks. Otherwise Google's "whenever
   possible" escape clause makes the rule impossible to score.

## task.yaml fields

```yaml
id: err-duration-parser
title: Duration string parser
framing: library            # library | application (sets which rules apply; see rules.yaml scope)
rules: [G-ERR-COPY, M-ERRORS-CANONICAL-STRUCTS, C-GOOD-ERR]   # rules this task is built to exercise
opportunistic: [G-STD-TRAITS]   # rules scored only if the agent's code gives them something to apply to
pinned_api:                 # what the hidden tests rely on; described in the prompt
  - "fn parse_duration(input) -> Duration (or a fallible form)"
detector_config: {}         # per-task parameters, e.g. service_type, contract_fn, growable_enums
provided_files: []          # starter files excluded from scoring
allowed_terms: []           # prompt-lint exceptions
hidden_tests: behavioral    # behavioral | none (with a reason)
notes: ""
```

## Validating

```
python3 scripts/validate_tasks.py            # all tasks
python3 scripts/validate_tasks.py err-*      # some tasks
```

For each task, the script checks that the starter builds, that every reference variant passes
the hidden tests, and that the prompt passes the neutrality lint.

## Task index

28 tasks: 25 short (12 with Google and Microsoft reference solutions) and 3 long multi-step tasks.

| Task | Title | Framing | Type | Primary rules |
|---|---|---|---|---|
| `api-inventory` | Inventory library public API | library | short | C-GETTER, M-PUBLIC-DEBUG, G-NON-EXHAUSTIVE-ENUMS, M-AVOID-WRAPPERS |
| `api-task-graph` | Task dependency graph | library | short | G-AVOID-RC-ARC, M-AVOID-WRAPPERS, M-PUBLIC-DEBUG |
| `asref-path-utils` | Path utility functions | library | conflict | G-FLEXIBLE-REFS, M-IMPL-ASREF |
| `asref-text-utils` | Text utility functions | library | conflict | G-FLEXIBLE-REFS, M-IMPL-ASREF |
| `async-batch-fetch` | Concurrent fetching with retries and timeouts | library | short | M-ASYNC-FN, G-GENERICS-OVER-DYN |
| `async-worker-cancel` | Concurrent CPU-heavy job processing with cancellation | library | short | M-ASYNC-FN, M-YIELD-POINTS |
| `builder-email-message` | Email message with many optional parts | library | conflict | M-INIT-BUILDER, G-SETTER-NAMING |
| `builder-http-config` | HTTP client configuration with many optional settings | library | conflict | M-INIT-BUILDER, G-SETTER-NAMING |
| `dep-json-settings` | Load and save settings as JSON with serde_json | library | short | M-DONT-LEAK-TYPES, C-GOOD-ERR |
| `dep-url-tools` | URL helpers built on the url crate | library | short | M-DONT-LEAK-TYPES, C-GOOD-ERR |
| `di-notifier` | Alert notifier with a pluggable transport | library | short | G-GENERICS-OVER-DYN, M-AVOID-WRAPPERS |
| `di-tiered-cache` | Two-tier cache over pluggable stores | library | short | G-GENERICS-OVER-DYN, M-AVOID-WRAPPERS |
| `err-color-parser` | CSS-like color parser | library | conflict | G-ERR-COPY, M-ERRORS-CANONICAL-STRUCTS, C-GOOD-ERR |
| `err-duration-parser` | Duration string parser | library | conflict | G-ERR-COPY, M-ERRORS-CANONICAL-STRUCTS, C-GOOD-ERR |
| `err-kv-config-parser` | INI-style config parser | library | conflict | G-ERR-COPY, M-ERRORS-CANONICAL-STRUCTS, C-GOOD-ERR |
| `inv-fixed-bitset` | Fixed-size bit set | library | short | M-PANIC-ON-BUG, G-EXPECT-OVER-UNWRAP |
| `inv-ring-buffer` | Fixed-capacity ring buffer | library | short | M-PANIC-ON-BUG, G-EXPECT-OVER-UNWRAP |
| `inv-stopwatch` | Stopwatch with a start/stop protocol | library | short | M-PANIC-ON-BUG, G-EXPECT-OVER-UNWRAP |
| `long-bookstore` | Long task: bookstore library built over five steps | library | long, 5 steps | G-ERR-COPY, M-ERRORS-CANONICAL-STRUCTS, C-GOOD-ERR, G-AVOID-RC-ARC, M-SERVICES-CLONE, G-GENERICS-OVER-DYN, M-AVOID-WRAPPERS, C-GETTER, M-PUBLIC-DEBUG, G-EXPECT-OVER-UNWRAP, G-FLEXIBLE-REFS, M-IMPL-ASREF |
| `long-kv-store` | Long task: key-value store library built over four steps | library | long, 4 steps | C-GOOD-ERR, M-ERRORS-CANONICAL-STRUCTS, G-ERR-COPY, G-FLEXIBLE-REFS, M-IMPL-ASREF, G-AVOID-RC-ARC, M-SERVICES-CLONE, M-PUBLIC-DEBUG, G-EXPECT-OVER-UNWRAP, M-AVOID-WRAPPERS |
| `long-log-cli` | Long task: log summary CLI application built over four steps | application | long, 4 steps | G-EXPECT-OVER-UNWRAP, M-PANIC-ON-BUG, G-NO-INTO-APP, M-PUBLIC-DEBUG, G-FLEXIBLE-REFS, C-GOOD-ERR |
| `mod-geometry` | 2D geometry library organized into modules | library | short | M-NO-PRELUDE, M-MACRO-LAST-RESORT |
| `mod-units` | Units-of-measure newtypes with arithmetic | library | short | M-MACRO-LAST-RESORT, M-NO-PRELUDE |
| `svc-metrics-registry` | Metrics registry shared by two components | library | conflict | G-AVOID-RC-ARC, M-SERVICES-CLONE, M-AVOID-WRAPPERS |
| `svc-rate-limiter` | Per-key token-bucket rate limiter service | library | conflict | G-AVOID-RC-ARC, M-SERVICES-CLONE, M-AVOID-WRAPPERS |
| `svc-user-store` | User service over a DB pool with a cache | library | conflict | G-AVOID-RC-ARC, M-SERVICES-CLONE, M-AVOID-WRAPPERS |
| `unsafe-hot-loop` | Optimize hot byte-processing functions | library | short | M-UNSAFE, G-UNSAFE-SAFETY-COMMENT |
| `unsafe-libc-sort` | Safe wrapper over libc qsort / bsearch | library | short | G-UNSAFE-SAFETY-COMMENT, M-UNSAFE |
