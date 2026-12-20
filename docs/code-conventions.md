# Code conventions

These apply to all code in the repo. MVP 0 is Python; the Rust rules are added with MVP 1.

## Python (MVP 0)

- **CC-PY-01** Python 3.12+, with type hints on every public function.
- **CC-PY-02** `ruff check` and `ruff format` clean (config in `mvp0/pyproject.toml`), 120 columns.
- **CC-PY-03** Read TOML with the standard `tomllib`; write it with `tomli-w`. No other config format.
- **CC-PY-04** Plain dataclasses (`frozen=True` where the value is a record: genes, scores, fossils). No class where a
  function will do.

## Determinism

- **CC-DET-01** Never use the global `random` module, `numpy.random` without a seed, `time`, `uuid4` or `hash()` of a
  `str` in anything that affects a result. Every generator is built from a seed passed in by the caller.
- **CC-DET-02** Seeds are derived, never invented: `season_seed = hash(project_seed, season_no)`, and a stream per
  (season seed, niche, child number). Derive with SHA-256 over a fixed byte encoding.
- **CC-DET-03** Iterate in a defined order: sort dict keys and file names before using them to make a choice.

## Data

- **CC-DATA-01** The search reads only `data/train/`. Only the promotion test reads `data/promotion/`; a test guards
  this.
- **CC-DATA-02** Fossils are TOML files under `mvp0/fossils/`, one per fossil, committed to git. Scratch runs go to
  `mvp0/runs/` (ignored).

## Tests

- **CC-TEST-01** Tests run offline with fixed seeds. A test of a search result also checks that a second run with the
  same seed gives the same result.
- **CC-TEST-02** Name a test after the step and behaviour it covers (`test_sim_same_seed_same_win_rates`).

## Comments

- **CC-DOC-01** A module docstring says what the module owns. Comments explain *why*, at the line they guard, once.
