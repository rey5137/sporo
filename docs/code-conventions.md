# Code conventions

The spec in `docs/spec/` defines what to build. These conventions apply to all code in the repo.

## Python (MVP 0)

- **CC-PY-01** Python 3.12+, with type hints on every public function.
- **CC-PY-02** `ruff check` and `ruff format` clean (config in `mvp0/pyproject.toml`), 120 columns.
- **CC-PY-03** Read TOML with the standard `tomllib`; write it with `tomli-w`. No other config format.
- **CC-PY-04** Plain dataclasses (`frozen=True` where the value is a record: genes, scores, fossils). No class where a
  function will do.

## Rust (MVP 1)

- **CC-RS-01** Use the stable toolchain in `engine/`. Run `cargo fmt` and
  `cargo clippy --workspace --all-targets --locked -- -D warnings`. Inherit the workspace lints. No `unsafe`.
- **CC-RS-02** Return typed error enums for failures callers can handle.
- **CC-RS-03** Use `BTreeMap` or sort explicitly when iteration affects a result. Never rely on `HashMap` order.
- **CC-RS-04** Keep I/O, clocks, environment access and global randomness out of rings 1 and 2 (R-ARC-09).
  Use D-62 for derived keys.

## Determinism (INV-1, `docs/spec/engine/24-determinism-replay.md`)

- **CC-DET-01** Never use the global `random` module, `numpy.random` without a seed, `time`, `uuid4` or `hash()` of a
  `str` in anything that affects a result. Every generator is built from a seed passed in by the caller (R-DET-03).
- **CC-DET-02** In MVP 0, seeds are derived, never invented: `season_seed = hash(project_seed, season_no)`, and a stream per
  (season seed, purpose, niche, child number). Derive with SHA-256 over the byte encodings of `mvp0/30` R-M0-16, and
  draw only from the generator in `sporo0/streams.py`: never `random.Random` or `numpy.random`, even with a seed,
  because their numbers may change between versions (R-DET-02, R-QA-08).
- **CC-DET-03** Iterate in a defined order: sort dict keys and file names before using them to make a choice.
- **CC-DET-04** Write files that are compared or committed (fossils, inputs, saved scores) in a fixed key order, so the
  same value is the same bytes.
- **CC-DET-05** Scores use plain Python floats with `+ - * /` only, summed in a fixed order. No `numpy` sum and no
  `math` function such as `exp` or `log` in anything that reaches a score (`mvp0/30` R-M0-05).
- **CC-DET-06** Work done in worker processes is joined in input order, and the worker count never reaches a result
  or a file (`mvp0/30` R-M0-13).

## Data (INV-2)

- **CC-DATA-01** The search reads only `data/train/`. Only the promotion test reads `data/promotion/`; a test guards
  this (AC-M0-05).
- **CC-DATA-02** Fossils are TOML files under `mvp0/fossils/`, one per fossil, committed to git. Scratch runs go to
  `mvp0/runs/` (ignored).

## Tests (`docs/spec/delivery/60-testing.md`)

- **CC-TEST-01** Tests run offline with fixed seeds. A test of a search result also checks that a second run with the
  same seed gives the same result (R-QA-02).
- **CC-TEST-02** Name a test after the step and behaviour it covers (`test_sim_same_seed_same_win_rates`) and name the
  `AC-*` it realises in its docstring (R-QA-03).

## Comments

- **CC-DOC-01** A module docstring says what the module owns and cites the spec ids it implements. Comments explain
  *why*, at the line they guard, once. Cite ids (`R-M0-06`, `INV-2`) rather than restating the spec.
