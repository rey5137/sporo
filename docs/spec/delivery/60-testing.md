# 60 — Testing and Quality

**Covers:** what tests must do, how determinism is tested, and the CI gates a change must pass.
**Read when:** adding tests for a rule, or changing what CI runs.
**Owns:** `R-QA-*`. Every `AC-*` in this spec tree is realised by a named test.

---

## 1. Tests

**R-QA-01** `MVP0` Tests run offline, with fixed seeds, and need no network, no clock and no machine-specific path.

**R-QA-02** `MVP0` **Twice, equal.** A test of any seeded result runs it twice and asserts equality, and where it
matters a third time with a different seed and asserts a difference (INV-1). At least one such test per seeded module
runs the two runs in separate processes with different `PYTHONHASHSEED` values: a salted hash or a set order gives the
same result twice inside one process.

**R-QA-03** `MVP0` A test is named after the step and behaviour it covers (`test_sim_same_seed_same_win_rates`), and the
`AC-*` it realises is named in its docstring.

**R-QA-04** `MVP0` **No loosening.** A test is never made to pass by a wider tolerance, fewer seeds or a weaker
assertion. A statistical test states its seed, its sample size and why its threshold cannot pass by chance.

**R-QA-05** `MVP0` The train/promotion wall (INV-2) and gates-before-scores (INV-3) each have a test that fails if the
rule is broken, not only a convention.

**R-QA-06** `MVP1` From MVP 1, each MVP adds a replay test: a stored season replays to the same winners from the stores
and the decisions log, without rebuilding (`engine/24` R-DET-12).

## 2. CI gates

**R-QA-07** `MVP0` Every pull request and every push to `main` runs, for `mvp0/` on Python 3.12 and 3.13: `ruff check`,
`ruff format --check` and `pytest`. One extra job, on one Python version, installs the pinned `gym-locm` and
runs the parity test of R-M0-15. A change merges only with CI green.
`MVP1` Keep these jobs and add the engine and SDK matrix, template comparison and golden run in `mvp1/31` §5.

**R-QA-08** `MVP0` The same seed must give the same result on every CI runner: a test that passes on one Python version
or operating system and fails on another is a determinism bug, never a flaky test.
`MVP1` The golden runs of the engine pin CPython 3.12.10 and compare with committed fixtures (D-85).
