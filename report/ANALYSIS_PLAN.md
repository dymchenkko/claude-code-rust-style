# Analysis plan

Written 2026-12-24, after the full run finished and **before any aggregate was computed**. Per-run
lines in the run logs (build, hidden tests, cost) had been seen during the run; no per-condition
style-rule numbers had been. Any later change to these definitions goes in `CHANGES.md`, with a
note on whether it was made after seeing results.

## Data

- One record per run × rule from the checker's `final` verdicts in `results/runs/*/*/r*/score.json`:
  28 tasks × 5 conditions × 3 reps = 420 runs. The public version holds back one condition (a community plugin), leaving 336 runs.
- Verdicts: `pass` = 1, `partial` = 0.5, `fail` = 0. `na` is excluded. A sensitivity check
  counts `partial` as 0 (strict).
- `judge` verdicts (M-UNSAFE, M-YIELD-POINTS, M-MACRO-LAST-RESORT) are excluded until the judge
  has run and been calibrated against human labels. They are reported separately.
- **Primary rule set:** the rules a task targets (`rules:` in `task.yaml`). **Secondary:**
  targeted plus `opportunistic:`.

## Rule groups

- **Google rules:** `source: google`, plus agreed rules that Google supports (`also_supported_by`
  links a Google section).
- **Microsoft rules:** likewise for Microsoft.
- **Agreed rules:** `kind: agreed`. These are the control: all conditions are scored against the same rules.
- **Hard conflicts** (the steerability headline): G-ERR-COPY vs M-ERRORS-CANONICAL-STRUCTS, and
  G-AVOID-RC-ARC vs M-SERVICES-CLONE. **Soft conflicts** are reported separately: G-FLEXIBLE-REFS vs
  M-IMPL-ASREF, G-SETTER-NAMING / G-NO-INTO-APP vs M-INIT-BUILDER.

## Questions and metrics

1. **Adherence.** Per condition, the mean score on the Google, Microsoft and agreed rule groups.
   The headline compares each condition with its own guide (C1 with Google, C2 and C3 with
   Microsoft) against C0 on the same rules. Spread across reps: the mean of each rep separately,
   reported as a range.
2. **Steerability.** For each hard-conflict rule, the per-condition pass rate on runs where it
   applies (k/n with a Wilson 95% interval), and the change from C0. A guide steers the code if
   C1 moves toward the Google rule and away from the Microsoft one, and C2/C3 do the opposite.
   Runs within a task are correlated, so intervals are optimistic. That is stated with the results.
3. *(Held back from the public version.)* For the community-plugin condition: on each conflict
   pair, which side its runs pass more often. It is not scored right or wrong on conflict rules.
4. **Cost.** Per run, summed over steps: `total_cost_usd` (an API-price estimate, not a charge),
   output tokens, input tokens including cache reads and writes, turns and wall time. Medians per
   condition and their ratio to C0. Excluded from cost: runs with `paused_before_steps` and the
   three rep-3 long-log-cli runs (C1–C3) that ran through a laptop sleep (see `CHANGES.md`).
5. **Decay.** Long tasks only: the mean score at each step's snapshot (`steps[].checker`) over
   rules that apply at that step, per condition.
6. **Correctness, as context.** Build success and hidden-test pass rate per condition. The
   runs that pass only with adapted hidden tests (`results/hidden-adaptations/`) are counted
   separately.

## Known confounds, checked rather than assumed

- **Claude Code version:** rep 1 ran partly on 2.1.332 and partly on 2.1.335. Reps 2 and 3 ran on
  2.1.335. Adherence is reported per rep, and rep 1 also by version.
