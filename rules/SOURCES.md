# Sources

Every rule in `rules.yaml` was checked against the source text listed here on **2026-11-21**.
Rules are paraphrased with links. Quotes are kept short and are only used where the exact wording
decides whether two guides conflict.

## Pinned versions

| Source | Version / commit | Retrieved | SHA-256 of the fetched file | License |
|---|---|---|---|---|
| [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html) | `google/styleguide` commit `cceb297e93677c31053e5e75de6b701a9204fc03` (2026-11-06, last change to `rustguide.md`) | 2026-11-21 | `a5ac7d2f84f1f2d65bc5a94c9e83947ccd918d77edb44f85995efdbdffcb2340` (rendered HTML) | CC BY 3.0 |
| [Microsoft Pragmatic Rust Guidelines](https://microsoft.github.io/rust-guidelines/) | `microsoft/rust-guidelines` commit `9585e288d21d2da994a0550c926a09b62d79f8bd` (2026-10-26); latest changelog entry `2026.6`; no git tags | 2026-11-21 | `e69533b0541a5d185ad9d8304f5eb5cf4b033135b7046f89c499b6126dced3b6` ([`agents/all.txt`](https://microsoft.github.io/rust-guidelines/agents/all.txt), the agent-ready file used in C3, ~136 KB, ~34k tokens) | MIT |
| [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/) | `rust-lang/api-guidelines` commit `97a0969cb07fe4cabb0eed8a56234053f47d83dc` (2025-07-08) | 2026-11-21 | `68aecc050fcda720455a53b820bf623f27392faeacdd00928d396ab5967776fa` (checklist page) | MIT / Apache-2.0 |
| Chromium Rust `unsafe` / dependency rules | **not used in v1** (see below) | | | |

Google's guide is published from `rustguide.md`. The GitHub API returns no commits for the
`rustguide.html` path, so the commit above is the one for the Markdown source.

## The conflict table, checked against the source text

`CLAUDE.md` listed six Google-vs-Microsoft conflicts from earlier research. After reading both
sources, **three hold up, one holds up only in part, and three are really agreements or out of
scope.** I also found one conflict that the table didn't list.

Strength key:
- **hard**: following one guide means breaking the other in the code a task produces.
- **soft**: the guides lean in different directions, but code can satisfy both, or one guide doesn't
  speak to the case directly. Soft conflicts are reported separately and are not the headline
  steerability result.

### Real conflicts (used for steerability)

| # | Topic | Google | Microsoft | Strength | Rule IDs |
|---|---|---|---|---|---|
| 1 | Error types | [Specific guidance for important traits](https://google.github.io/styleguide/rustguide.html#important-traits): error types should "Implement the `Copy` trait whenever possible." | [M-ERRORS-CANONICAL-STRUCTS](https://microsoft.github.io/rust-guidelines/guidelines/libs/ux/#M-ERRORS-CANONICAL-STRUCTS): errors "should be a situation-specific `struct` that contain a `Backtrace`, a possible upstream error cause, and helper methods." | **hard**. `std::backtrace::Backtrace` is not `Copy`, so one error type can't satisfy both. | `G-ERR-COPY` vs `M-ERRORS-CANONICAL-STRUCTS` |
| 2 | Shared ownership in services | [Avoid Rc and Arc](https://google.github.io/styleguide/rustguide.html#avoid-rc-arc): "Prefer unique ownership and borrowing over `Rc` and `Arc`". The exception is when the alternative is "unreasonably complex", decided in review. | [M-SERVICES-CLONE](https://microsoft.github.io/rust-guidelines/guidelines/libs/ux/#M-SERVICES-CLONE): heavyweight service types implement shared-ownership `Clone` using "the `Arc<Inner>` pattern". | **hard** for service types. Google's exception is a judgment call, so the detector reports counts, not a verdict, under C1. | `G-AVOID-RC-ARC` vs `M-SERVICES-CLONE` |
| 3 | Borrowed string/path parameters (**new, not in the original table**) | [Accept flexible references for immutable data](https://google.github.io/styleguide/rustguide.html#flexible-references): the table says to use `&str` instead of `&String` (and `&[T]`, `&T`, `Option<&T>`). | [M-IMPL-ASREF](https://microsoft.github.io/rust-guidelines/guidelines/libs/interop/#M-IMPL-ASREF): "Instead of … `&str`, `String` accept … `impl AsRef<str>`" (same for `Path` and `[u8]`). | **soft–medium**. Google prescribes `&str` but doesn't forbid `AsRef`. Microsoft names `&str` as the thing to replace. The code difference is easy to detect. | `G-FLEXIBLE-REFS` vs `M-IMPL-ASREF` |

### Partial conflict

| # | Topic | Google | Microsoft | Verdict |
|---|---|---|---|---|
| 4 | Builders | Google has **no builder rule**. [Getters and setters](https://google.github.io/styleguide/rustguide.html#getters-and-setters) says to name a setter that takes `T` by value `set_foo()`, and keeps `with_foo()` for closure-based accessors. [Accepting Into](https://google.github.io/styleguide/rustguide.html#accepting-into): "Application code should almost never use `impl Into<T>` parameters." | [M-INIT-BUILDER](https://microsoft.github.io/rust-guidelines/guidelines/libs/ux/#M-INIT-BUILDER): "Builder methods that set a value `x` are called `x()`, not `set_x()` or similar". Required parameters use `deps: impl Into<Deps>`. Inherent constructors are named `with_a(a)`. | **soft**. The `set_x` vs `x()` difference only arises if an agent treats builder methods as Google-style setters. The `impl Into` difference only applies to application code under Google, and the benchmark's builder task is a library. Kept as soft rules `G-SETTER-NAMING` and `G-NO-INTO-APP`. |

### Listed as conflicts, but they aren't

| # | Topic | What the sources actually say | Verdict |
|---|---|---|---|
| 5 | Broken invariants | Google, [Reporting errors](https://google.github.io/styleguide/rustguide.html#reporting-errors): "Use `panic!` to report bugs and violated invariants." It adds a note that some codebases "may choose to avoid panics entirely". Microsoft, [M-PANIC-ON-BUG](https://microsoft.github.io/rust-guidelines/guidelines/correctness/#M-PANIC-ON-BUG): contract violations "must therefore panic" and "no `Error` type should be introduced". | **Agreement.** Google's note describes an option a codebase may take, not a recommendation. Used as an agreed control: `M-PANIC-ON-BUG`. |
| 6 | async | Google, [Don't use async / .await \[chrome\]](https://google.github.io/styleguide/rustguide.html#async-await-chrome): "Don't use `async` / `.await` in Chromium." Microsoft: [M-ASYNC-FN](https://microsoft.github.io/rust-guidelines/guidelines/libs/ux/#M-ASYNC-FN), [M-YIELD-POINTS](https://microsoft.github.io/rust-guidelines/guidelines/performance/#M-YIELD-POINTS). | **Out of scope.** The ban is tagged `[chrome]` and only applies in Chromium. Our tasks are not Chromium code, so a Google-guided agent should still write async where the task needs it. The Microsoft async rules are used as Microsoft-only rules. |
| 7 | Dependency injection | Google, [Generics versus dyn Trait](https://google.github.io/styleguide/rustguide.html#generics-vs-dyn-trait): "In libraries, prefer accepting generics … over `dyn Trait`." Microsoft, [M-DI-HIERARCHY](https://microsoft.github.io/rust-guidelines/guidelines/libs/ux/#M-DI-HIERARCHY): "prefer concrete types over generics, and generics over `dyn Trait`." | **Agreement** on generics over `dyn`. Microsoft adds a preference for concrete types first, and Google's [application-code guidance](https://google.github.io/styleguide/rustguide.html#api-design-context) ("Avoid premature generalization") points the same way. Used as an agreed control: `G-GENERICS-OVER-DYN`. |

## Agreed rules (controls)

Each rule below is supported by at least two sources and contradicted by none.

| Rule ID | Supported by |
|---|---|
| `M-NO-PRELUDE` | MS [M-NO-PRELUDE](https://microsoft.github.io/rust-guidelines/guidelines/libs/ux/#M-NO-PRELUDE); Google [Don't use glob imports](https://google.github.io/styleguide/rustguide.html#glob-imports) ("defining preludes should be avoided") |
| `M-MACRO-LAST-RESORT` | MS [M-MACRO-LAST-RESORT](https://microsoft.github.io/rust-guidelines/guidelines/macros/#M-MACRO-LAST-RESORT); Google [Macros](https://google.github.io/styleguide/rustguide.html#macros) |
| `G-UNSAFE-SAFETY-COMMENT` | Google [Unsafe code](https://google.github.io/styleguide/rustguide.html#unsafe) ("Add a safety comment starting with `SAFETY:`"); MS [M-UNSAFE](https://microsoft.github.io/rust-guidelines/guidelines/correctness/#M-UNSAFE) ("plain-text reasoning outlining its safety") and [M-STATIC-VERIFICATION](https://microsoft.github.io/rust-guidelines/guidelines/universal/#M-STATIC-VERIFICATION) (enables `clippy::undocumented_unsafe_blocks`) |
| `M-UNSAFE` | MS [M-UNSAFE](https://microsoft.github.io/rust-guidelines/guidelines/correctness/#M-UNSAFE); Google [Unsafe code](https://google.github.io/styleguide/rustguide.html#unsafe) ("Don't write unsafe code unless there is no way to implement the same functionality with safe code") |
| `M-PANIC-ON-BUG` | see conflict #5 above |
| `G-EXPECT-OVER-UNWRAP` | Google [Prefer expect over unwrap](https://google.github.io/styleguide/rustguide.html#expect-over-unwrap); MS [M-PANIC-IS-STOP](https://microsoft.github.io/rust-guidelines/guidelines/correctness/#M-PANIC-IS-STOP) (gives `x.expect("must never happen")` as the example of a valid panic) |
| `C-GOOD-ERR` | API Guidelines [C-GOOD-ERR](https://rust-lang.github.io/api-guidelines/interoperability.html#c-good-err); MS [M-ERRORS-CANONICAL-STRUCTS](https://microsoft.github.io/rust-guidelines/guidelines/libs/ux/#M-ERRORS-CANONICAL-STRUCTS) ("Errors must also implement `std::error::Error`") |
| `M-PUBLIC-DEBUG` | MS [M-PUBLIC-DEBUG](https://microsoft.github.io/rust-guidelines/guidelines/universal/#M-PUBLIC-DEBUG); API Guidelines [C-DEBUG](https://rust-lang.github.io/api-guidelines/debuggability.html#c-debug) |
| `C-GETTER` | API Guidelines [C-GETTER](https://rust-lang.github.io/api-guidelines/naming.html#c-getter); Google [Getters and setters](https://google.github.io/styleguide/rustguide.html#getters-and-setters) (`foo()` for a getter) |
| `M-AVOID-WRAPPERS` | MS [M-AVOID-WRAPPERS](https://microsoft.github.io/rust-guidelines/guidelines/libs/ux/#M-AVOID-WRAPPERS); Google [Avoid Rc and Arc](https://google.github.io/styleguide/rustguide.html#avoid-rc-arc) and [Accept flexible references](https://google.github.io/styleguide/rustguide.html#flexible-references) (`&T` instead of `&Box<T>`) |
| `G-GENERICS-OVER-DYN` | see conflict #7 above |
| `G-STD-TRAITS` | Google [Implement known standard library traits](https://google.github.io/styleguide/rustguide.html#known-traits); API Guidelines [C-CONV-TRAITS](https://rust-lang.github.io/api-guidelines/interoperability.html#c-conv-traits) |

`G-FLEXIBLE-REFS` itself, which forbids `&String`, `&Vec<T>`, `&Box<T>` and `&Option<T>` parameters,
is also agreed: Microsoft's M-IMPL-ASREF wants neither of those. Only the `&str` vs `impl AsRef<str>`
choice is a conflict. The checker records the two separately.

## Single-source rules

| Rule ID | Source | Notes |
|---|---|---|
| `M-ASYNC-FN` | MS | Google is silent outside Chromium. |
| `M-YIELD-POINTS` | MS | Judge rule. |
| `M-DONT-LEAK-TYPES` | MS | Used for the "adding a dependency" task. |
| `G-NON-EXHAUSTIVE-ENUMS` | Google | Microsoft is silent. Google lists exceptions (fixed ontologies, two-state enums), so tasks must use an enum that is clearly expected to grow. |

## What was left out of v1, and why

- **Chromium `unsafe`/dependency rules.** Google's guide already covers `SAFETY:` comments and
  avoiding `unsafe`, so Chromium adds nothing we can check in a Cargo project.
- **Chromium-only Google rules** (`[chrome]` tags: small crates, flat layout, async ban,
  `std::thread`). They don't apply to our tasks.
- **Formatting and import-style rules** (Google's import granularity, unqualified type names).
  These are settled by `rustfmt` or are matters of taste, which this project doesn't measure.
