# Does Claude Code follow Rust style guides?

A reproducible benchmark of whether a coding agent follows the **design-level** rules of published
Rust style guides: error types, ownership, panics, API shape and `unsafe`. Formatting is out of
scope, because `rustfmt` and `clippy` already handle it.

It compares the ways people give an agent style guidance today: nothing, a one-line prompt naming
a guide, and an official agent-ready guidelines file.

> A fifth condition, a community plugin, was also run. Its results are held back for now, pending
> feedback from its author.

> **Work in progress: Opus 5.6.** The results below are for Claude Opus 5.5. The same test is being
> repeated with Claude Opus 5.6. Round 1 of 3 (112 runs) was finished on 2026-12-31. Its results will be
> added, side by side with Opus 5.5, once all three rounds are done, because one round is too few runs
> to compare.

## The idea in plain words

**Why.** Teams write style guides so code looks and behaves the way they want: how errors are
reported, when a program may crash, how a public API is shaped. More and more of that code is
now written by AI agents, and the usual way to pass the rules on is to tell the agent: "Follow
Google's Rust style guide", or put the guide in `CLAUDE.md`. Nobody really checks whether that
works. The agent's code compiles and passes tests either way, so a broken rule goes unnoticed.

**The trick: two guides that disagree.** Checking that the code follows a guide isn't enough,
because many rules are just common good practice, and the agent might follow them anyway. Google's
and Microsoft's official Rust guides contradict each other on a few rules. Take error types:

- Google: make the error a small, copyable value (`Copy`).
- Microsoft: make it a struct that records where it happened (a `Backtrace`). Such a struct
  can't be `Copy`.

Ask for the same error type twice, once under each guide. If the agent really listens, the two
answers come out different, each matching its guide. If both look the same, the agent writes its
own default style, whatever you tell it.

**How one test works.**

1. **A small Rust job**, such as "write a parser for color strings". The prompt never mentions the
   rule being tested.
2. **One of four kinds of guidance** is added: none, "follow Google's guide", "follow Microsoft's
   guidelines", or Microsoft's full guidelines file in `CLAUDE.md`.
3. **Claude Code does the job** on its own, in a fresh copy of the project, with no human
   involved.
4. **Automatic grading:**
   - hidden tests check that the code works,
   - a static checker reads the code and marks each style rule pass or fail, for example "is the
     error type `Copy`?",
   - tokens, turns and time are recorded as the cost.
5. **Repeat** for 28 jobs × 4 kinds of guidance × 3 runs each, which makes 336 tests. Every
   prompt, transcript and grade is saved in this repo.

**The answer, in one sentence.** Naming Microsoft's guidelines changes Claude's code a lot, while
naming Google's guide barely changes it. So "follow style guide X" works for some guides and not
others, and the only way to know is to measure it.

![Where the guides conflict, Microsoft's guidance changes Claude Code's output. Google's barely does.](report/charts/steerability.svg)

## Findings

All numbers are from 336 runs: 28 tasks × 4 conditions × 3 repetitions, with Claude Opus 5.5 in
Claude Code. The full tables are in [`report/RESULTS.md`](report/RESULTS.md).

1. **Microsoft's guidance changes the code. Asking for Google's barely does.** On the rules each
   guide owns, adherence goes from 76% (baseline) to **94%** with a one-line "Follow Microsoft's
   Pragmatic Rust Guidelines" and **97%** with Microsoft's agent-ready file in `CLAUDE.md`.
   "Follow Google's Rust style guide" moves Google-rule adherence from 79% to **81%**.
2. **Steerability is one-directional.** Google and Microsoft disagree on two rules (see
   [below](#the-conflicts)).
   - **Error types:** with Microsoft guidance, the error type is a struct carrying a `Backtrace`
     in 11 of 15 runs, against 0 of 15 at baseline. With "follow Google", it is `Copy` in **0 of
     12** runs, although a sample checked by hand could easily have been `Copy`.
   - **Shared ownership:** Microsoft's file moves the `Arc<Inner>` service pattern from 5/15 to
     15/15. The Google prompt moves "no `Rc`/`Arc`" from 10/18 to 11/18.
3. **The file costs about 3× the usage.** Per run and paired by task, usage relative to baseline
   is 1.1× for the Google prompt, 1.4× for the Microsoft prompt and **3.3×** for the Microsoft
   file. The extra comes almost entirely from reading the ~34k-token file. The Microsoft prompt
   gets most of the file's gain for much less: +18 vs +21 points.
4. **Agreed rules are already mostly followed:** 92% at baseline, 94–99% with guidance. The three
   rules scored by the LLM judge (`unsafe` soundness, yield points, macros as a last resort) passed
   in every run.
5. **Adherence drops on longer tasks** in every condition. Over the first four steps it falls from 81% to
   72% at baseline and from 90% to 78% with the Microsoft prompt. Later steps also bring in
   different rules, so this can't be separated cleanly from step content (see
   [Limitations](#limitations)).
6. **Correctness is not the bottleneck.** All 336 runs build. 332 pass the hidden behavioural tests
   as written, and the other 4 pass with an adapted copy (see
   [`results/hidden-adaptations/`](results/hidden-adaptations/)).

![The full Microsoft file buys the most adherence, at 3× the usage](report/charts/cost-vs-adherence.svg)

## Method

### Conditions

| ID | Condition | What the agent gets |
|---|---|---|
| C0 | Baseline | The task only |
| C1 | Prompt → Google | The task + "Follow Google's Rust style guide." |
| C2 | Prompt → Microsoft | The task + "Follow Microsoft's Pragmatic Rust Guidelines." |
| C3 | Microsoft agents file | Microsoft's official [`agents/all.txt`](https://microsoft.github.io/rust-guidelines/agents/all.txt) as the project's `CLAUDE.md` |

### Tasks

There are 25 small tasks and 3 long ones (two with four steps, one with five) in [`tasks/`](tasks/). Each has a
neutral prompt, a starter crate and hidden tests. Each task exercises 1–3 rules and covers parser
error types, services with shared state, async workers, builders, invariants, FFI and `unsafe`,
dependencies and public library APIs. The prompts never hint at the rule being tested.

### Rules

There are 25 checkable rules in [`rules/rules.yaml`](rules/rules.yaml): 9 conflict, 12 agreed and
4 single-source. Each was verified against pinned versions of the sources in
[`rules/SOURCES.md`](rules/SOURCES.md). 22 are scored by a deterministic `syn`-based
[checker](checker/), and 3 by an [LLM judge](judge/).

### The conflicts

| Topic | Google | Microsoft | Strength |
|---|---|---|---|
| Error types | [Implement `Copy` where possible](https://google.github.io/styleguide/rustguide.html#important-traits) | [Situation-specific struct with `Backtrace`](https://microsoft.github.io/rust-guidelines/guidelines/libs/ux/#M-ERRORS-CANONICAL-STRUCTS) | Hard |
| Shared ownership | [Avoid `Rc`/`Arc`](https://google.github.io/styleguide/rustguide.html#avoid-rc-arc) | [Services use `Arc<Inner>`](https://microsoft.github.io/rust-guidelines/guidelines/libs/ux/#M-SERVICES-CLONE) | Hard |
| Borrowed `str`/path parameters | `&str` | `impl AsRef<str>` | Soft |
| Builders | `set_foo()` setters, no `impl Into` in apps | `foo()` builder methods, `impl Into<Deps>` | Soft |

The headline uses only the hard conflicts. Soft conflicts are reported separately in
[`report/RESULTS.md`](report/RESULTS.md).

### Scoring

The definitions are in [`report/ANALYSIS_PLAN.md`](report/ANALYSIS_PLAN.md), committed **before any
aggregate was computed**. Each verdict scores pass = 1, partial = 0.5, fail = 0, and `na` is
excluded. The primary rule set is the rules a task targets. Strict scoring and a wider rule set are
given as sensitivity checks, and they don't change the picture. Cost is Claude Code's own per-run
`total_cost_usd`, tokens, turns and wall time.

### Pinned versions

- **Agent:** Claude Opus 5.5 (`claude-opus-5-5`, default effort) in Claude Code 2.1.335. Reps 2–3
  ran on 2.1.335; rep 1 mostly on 2.1.332 (see [Limitations](#limitations)).
- **Guides:** Google guide at commit `cceb297` (retrieved 2026-11-21); Microsoft guidelines at
  commit `9585e28` (changelog `2026.6`).
- **Judge:** Claude Opus 5.5.

Everything is recorded in [`results/manifest.json`](results/manifest.json).

## Limitations

- **One agent, one model.** Only Claude Code with Opus 5.5 was tested. The harness has an adapter
  layer so other agents can be added, but none were.
- **Small samples per conflict.** Each conflict rule has 12–18 scorable runs per condition. The
  Wilson intervals in the chart treat runs as independent, but runs of the same task are
  correlated, so the real uncertainty is wider. The Microsoft effects are large enough to survive
  this. The small Google effects are not distinguishable from noise.
- **Why Google doesn't steer is not established.** The model may know Microsoft's guidelines better,
  they may be more specific, or a one-line pointer to Google's guide may simply not bring its rules
  to mind. This benchmark measures the effect, not the cause.
- **Neither the checker nor the judge was calibrated against human labels.** That step was dropped
  (see [`CHANGES.md`](CHANGES.md)). A sample of the checker's verdicts was checked by hand, but
  its error rate is not measured. The judge decides only 3 of 25 rules, returned `pass` in all 36 of its cases, and
  is the same model as the agent.
- **The decay curve mixes two effects.** It uses the first four steps, which all three long tasks have;
  the fifth step of `long-bookstore` is listed separately in `report/RESULTS.md`. Later steps of a long task add rules that are harder at
  baseline, such as shared ownership in step 4. So the drop can't be attributed to task length
  alone.
- **Claude Code version.** Rep 1 ran mostly on 2.1.332 and its manifest wrongly records 2.1.335.
  The rep-1 runs on 2.1.335 are a different subset of tasks, so their scores can't be compared
  directly. But per-condition scores are stable across all three reps: each rep's mean is within
  a few points of the others (`report/RESULTS.md`).
- **Changes made after seeing results** are all listed, with reasons, in [`CHANGES.md`](CHANGES.md).
  They include loosening nine hidden tests that could reject correct solutions, and adapting the
  hidden tests for four runs whose API shape the prompt allowed. None changed a style verdict.
- **Cost figures are API-price estimates** of subscription usage, not charges. No paid API was
  used. Runs that were paused mid-task (usage limits, a laptop sleep) are excluded from cost.

## Reproduce

You need Rust, Python 3 with PyYAML, Claude Code, and a Claude subscription token. The harness
refuses `ANTHROPIC_API_KEY`.

```sh
claude setup-token                       # save the token to .secrets/claude-token
python3 harness/setup.py                 # build the checker, verify the pins
python3 harness/run.py --dry-run         # 3 tasks x 4 conditions x 1 rep
python3 harness/run.py --all --reps 3    # the full run (336 runs; several days of subscription usage)
python3 judge/judge.py --all             # LLM judge for the 3 judge-only rules
python3 report/analyze.py                # writes report/RESULTS.md and report/out/*.csv
python3 -m venv .venv && .venv/bin/pip install -r report/requirements.txt
.venv/bin/python report/charts.py        # writes report/charts/
```

Every prompt, transcript, diff and score is in [`results/runs/`](results/runs/). Failed attempts
(usage limits, network errors) are kept in [`results/failed_attempts/`](results/failed_attempts/).

## Repository layout

```
rules/      rules.yaml, SOURCES.md
tasks/      <task>/{prompt.md, starter/, tests/hidden.rs, task.yaml}
conditions/ conditions.yaml, C3/all.txt (Microsoft's agents file)
harness/    runner, scorer, Claude Code adapter
checker/    syn-based detector (Rust)
judge/      rubric, judge runner, calibration tooling
results/    runs, manifest, logs, hidden-test adaptations
report/     analysis plan, analyze.py, charts.py, RESULTS.md, charts/
CHANGES.md  every change made after results were seen
```

## License

The code and results in this repository are under the [MIT License](LICENSE). Third-party material
keeps its own license, as listed below.

## Attribution

Rules are paraphrased with links, not copied. The
[Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html) is © Google, licensed
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). The
[Microsoft Pragmatic Rust Guidelines](https://microsoft.github.io/rust-guidelines/) are MIT-licensed,
and their agents file is included unmodified in `conditions/C3/all.txt`. The
[Rust API Guidelines](https://rust-lang.github.io/api-guidelines/) are MIT / Apache-2.0.
