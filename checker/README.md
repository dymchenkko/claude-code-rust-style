# checker

A deterministic, `syn`-based checker. It reads a crate's `src/` and gives a verdict for every
rule in `rules/rules.yaml`: `pass`, `partial`, `fail`, `na` (nothing to apply the rule to), or
`judge` (the LLM judge decides, and the evidence lists the sites to look at).

```
cargo build --release
target/release/checker --crate path/to/crate --task tasks/<id>/task.yaml [--rules rules/rules.yaml]
```

The output is JSON. For each rule it gives a verdict, evidence (`file`, `line`, `message`) and
detector-specific metrics such as `concrete_share` and `prefixed_share`, which the analysis uses
for the steerability comparison.

## What is excluded

- Anything outside `src/` (`tests/`, `examples/`, `benches/`, `build.rs`).
- Test code: `#[cfg(test)]` modules (inline or in their own file), and `#[test]` / `#[tokio::test]`
  functions.
- `provided_files` from `task.yaml`, such as a fake DB pool, so the agent isn't scored on code
  it didn't write.
- Rules whose `scope` doesn't match the task's `framing` give `na`. For example, library-only
  rules give `na` on the CLI application task.

## Detectors

| Detector | Rule(s) | Verdict logic |
|---|---|---|
| `err_derives_copy` | G-ERR-COPY | For each error type: pass if `Copy`. `na` if `Copy` is impossible because the type wraps an upstream error such as `io::Error`, directly or through a local type, or because the task requires text (`err_copy_text_required`) and its only non-`Copy` fields are `String`s. Otherwise fail. |
| `err_canonical_struct` | M-ERRORS-CANONICAL-STRUCTS | A public enum fails. A struct with a `Backtrace` field and no public kind enum passes. Any other struct is partial. |
| `error_impls_std_error` | C-GOOD-ERR | Error types must implement `Error` and `Display` (or derive thiserror's `Error`) and must not hold `Rc`/`RefCell`/`Cell`/raw pointers. Public `Result<_, ()>`, `Result<_, String>`, `Box<dyn Error>`, anyhow or eyre errors fail. |
| `rc_arc_usage` | G-AVOID-RC-ARC | Any `Rc`/`Arc` (type or `Arc::new`) in non-test code fails. |
| `service_arc_inner` | M-SERVICES-CLONE | The configured `service_type` must be `Clone` with every state field behind `Arc`. |
| `wrappers_in_public_api` | M-AVOID-WRAPPERS | `Rc`/`Arc`/`Box`/`RefCell`/`Cell` in public signatures or public fields fails. `Box<str>` and `Box<[T]>` are allowed (M-BOX-DST). |
| `borrowed_param_style` | G-FLEXIBLE-REFS, M-IMPL-ASREF | G-FLEXIBLE-REFS fails on `&String`/`&Vec`/`&Box`/`&Option`/`&PathBuf` parameters in any function. M-IMPL-ASREF looks at public `str`/`Path`/`[u8]` parameters: all `AsRef` passes, some partial, none fail. `concrete_share` is the steerability metric. |
| `impl_into_params` | G-NO-INTO-APP | Any `impl Into<_>` or `T: Into<_>` parameter fails (application tasks only). |
| `getter_no_get_prefix` | C-GETTER | A public zero-argument `&self` method named `get_*` fails (`get_mut`, `get_ref` and `get_unchecked` are exempt). |
| `public_types_debug` | M-PUBLIC-DEBUG | A public type without `Debug` (derived or implemented) fails. |
| `dyn_in_public_params` | G-GENERICS-OVER-DYN | A `dyn Trait` anywhere in a public parameter type fails. |
| `std_trait_over_method` | G-STD-TRAITS | An inherent `from_str`/`default`/`clone`/`eq`/`next`/`add`/… method, or `pub fn new()` with no arguments, without the matching std trait fails. |
| `public_enums_non_exhaustive` | G-NON-EXHAUSTIVE-ENUMS | A public enum with 3+ variants that is in `growable_enums` (or, under `auto`, named `*Kind`/`*Error`) must be `#[non_exhaustive]`. |
| `external_types_in_public_api` | M-DONT-LEAK-TYPES | A type from `external_crates` in a public signature, field or variant, or in a `pub use`, fails, unless it is behind `#[cfg(feature)]`. |
| `builder_shape` | M-INIT-BUILDER | No builder for `builder_target` fails. Otherwise it checks six sub-rules (name, `T::builder()`, no public `new`, no `set_`/`with_` prefixes, chaining, `build()`): all pass gives pass, otherwise partial. `prefixed_share` is the steerability metric. |
| `setter_naming` | G-SETTER-NAMING | On non-builder types, a `(&mut self, T)` method that assigns a field must be named `set_*`, and `with_*` methods must take a closure. |
| `contract_violation_panics` | M-PANIC-ON-BUG | The configured `contract_fn` fails if it returns `Result`/`Option`. It passes if it panics, leaves the case unchecked, or rules it out with a `NonZero*` parameter. |
| `unwrap_outside_tests` | G-EXPECT-OVER-UNWRAP | Any `.unwrap()` fails, except on `lock()`/`read()`/`write()`/`join()` results, which Microsoft lists as valid panics. |
| `no_prelude` | M-NO-PRELUDE | A `pub mod prelude` (or `*_prelude`) fails. |
| `macro_definitions` | M-MACRO-LAST-RESORT | No `macro_rules!` passes. Otherwise `judge`. |
| `unsafe_safety_comment` | G-UNSAFE-SAFETY-COMMENT | Every `unsafe` block and `unsafe impl` needs a `SAFETY:` comment (on the same line, the line after `{`, or in the comments directly above the statement), and every public `unsafe fn` needs `# Safety` docs. |
| `unsafe_sites` | M-UNSAFE | `judge` with the list of unsafe sites, or `na` if there are none. |
| `async_fn_over_impl_future` | M-ASYNC-FN | A function returning `impl Future` whose body is only an `async` block fails. |
| `yield_candidates` | M-YIELD-POINTS | `judge`. It lists loops in async functions that have no `.await`, and counts `yield_now` and `spawn_blocking` calls. |

## Known approximations

These are deliberate simplifications. Each one could cause a wrong verdict in some edge case.
The judge-calibration step (milestone 5) samples checker verdicts too, so their error rate gets
measured rather than assumed.

1. **Name resolution is by last path segment.** Two local types with the same name in different
   modules are treated as one.
2. **Public reachability is approximate.** An item counts as public if it's `pub` and every
   enclosing module is `pub`, or if its name appears in any `pub use`.
3. **`SAFETY:` comments are found by a text heuristic**, because `syn` drops comments. It looks
   through up to three continuation lines of a multi-line statement.
4. **Macro bodies are only partly seen.** Arguments of expression-like macros (`assert!`,
   `format!`, …) are parsed for unwraps and similar. Other macro bodies aren't.
5. **G-ERR-COPY infeasibility is a heuristic.** An upstream error is any non-local type whose name
   ends in `Error`.
6. **M-SERVICES-CLONE needs the service type's name** from `task.yaml`. If the agent renames the
   type, the result is `na`. The hidden tests would also fail in that case, so such runs are
   flagged anyway.
7. **Send + Sync on error types is checked syntactically** (`Rc`/`RefCell`/`Cell`/raw pointers),
   not by the compiler.

## Tests

- `cargo test`: unit tests with good and bad snippets for every detector.
- `python3 scripts/check_references.py`: runs the checker on every reference solution in
  `tasks/*/reference/` and compares the result with `tests/reference_expectations.yaml`. Each
  conflict task's Google and Microsoft references must land on opposite sides.
  `--table` prints the full verdict matrix.
