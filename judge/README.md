# judge

An LLM judge for the three rules the checker can't decide: `M-UNSAFE`, `M-YIELD-POINTS` and
`M-MACRO-LAST-RESORT`. The checker handles everything else. It also narrows these three down: it
reports `na` when there is no `unsafe`, no async loop or no macro definition, and passes the sites
it found to the judge.

## How it works

- **Rubric:** `rubric.yaml` has pass, fail and na criteria for each rule, paraphrased from the
  pinned Microsoft guidelines (`conditions/C3/all.txt`), with links to the full rule.
- **What the judge sees:** the rubric, the task prompt and the agent's source files with line
  numbers. Files the task author provided are marked as such. The judge never sees the
  condition, the transcript, the CLAUDE.md, or the checker's other verdicts.
- **How it runs:** through Claude Code headless (`claude -p`) on the subscription token, with no
  tools, its own short system prompt, an isolated config, and `--json-schema` structured output.
  It never uses a paid API.
- **Output:** `judge.json` in each run directory, with one entry per rule: `rule_id`, `verdict`,
  a one-sentence `justification`, per-site verdicts, the model, and a hash of the rubric.
  If the rubric changes, the affected verdicts are re-judged on the next pass.
- **Model:** `claude-opus-5-5`, pinned in `judge.py`.

```
python3 judge/judge.py --all              # after a batch has been scored
python3 judge/test_examples.py            # 8 hand-written sanity cases (8/8 on 2026-11-27)
```

## Calibration

**Not done for the published results** (owner's decision, 2026-12-25). The judge's verdicts are
reported as uncalibrated. The tooling below still works, for anyone who wants to add human labels.

The sanity cases are deliberately clear-cut. They show that the pipeline and the rubric work, but
they don't measure accuracy. Accuracy comes from real agent output labelled by a human:

```
python3 judge/calibrate.py sample --judge 30 --checker 15
#   then fill in `human:` in judge/calibration/labels.yaml, reading judge/calibration/cases/NN.md
python3 judge/calibrate.py report         # agreement + Cohen's kappa -> judge/calibration/report.md
```

- **Blind labels:** each case file shows only the rule, the rubric, the task and the code. Which
  run, which condition and the machine's verdict are in `key.json`, which you open only after
  labelling.
- **Checker audit:** the same sample also includes about 15 checker verdicts, mixed in with the
  judge cases, so the deterministic detectors' error rate gets measured too.

**Timing:** calibration runs after the full run (milestone 6), not before it. The dry-run tasks
contain no `unsafe`, async or macro code, so they produce nothing to calibrate on. The judge only
reads saved output, so judging later doesn't change any run.

## Limitations

- An agent's code comments can name a style guide, which reveals the condition. The system prompt
  tells the judge to ignore such mentions, but that can't be guaranteed.
- One judge call per verdict, and Claude Code exposes no temperature setting. Judge variance isn't
  measured beyond the human-agreement rate.
- The judge and the agent are the same model family, which may bias it. The human labels are the
  check on that.
