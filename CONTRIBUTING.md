# Contributing

Thanks for helping. Sporo is in **early development**: the spec in `docs/spec/` covers the whole design, and code
starts with MVP 0 (`mvp0/`, Python). Questions, design feedback and typo fixes are welcome now.

Questions and ideas go to GitHub Discussions; bugs and tasks to Issues.

Sporo is built first for game designers who can code (SPEC.md §0, P-8). Examples, defaults and error messages are
written for them first. If you balance a game with bots today, feedback on the habitat contract (`concept/10` §6) is
the most useful thing you can send.

---

## Finding your way around the spec

`docs/spec/` is the source of truth. You don't need to read all of it.

- Start at **[`docs/spec/SPEC.md`](docs/spec/SPEC.md)**: its §1 routing table tells you which child file covers your
  area. Each child file says in its first lines what it covers and which ids it owns.
- **Ids:** `INV-*` invariants and `P-*` principles (SPEC.md), `R-<AREA>-nn` rules and `AC-<AREA>-nn` acceptance
  criteria (child files), `D-*` decisions and `Q-*` open questions (`reference/92`). Search for one with
  `grep -rn 'R-M0-06' docs/spec`.
- Every rule carries the MVP that builds it (`MVP0` … `Later`). A rule for a later MVP is design intent, not work.
- **Cite ids, don't restate the spec** in code comments, commit messages or new docs (`R-DET-02`, `AC-M0-05`,
  `INV-2`).
- If code and spec disagree, or the spec is silent, open an issue rather than picking one.
- The spec and the plan hold what to build, never progress: no checkboxes, status columns or work logs. MVP status is
  read from git (`mvpN-<name>` branches, `mvpN-verified` tags).
- **[`docs/architecture/ARCHITECTURE.md`](docs/architecture/ARCHITECTURE.md)**: how Sporo is built: its parts, crate
  layout, flows, extension seams and the checks that guard them. It is design, not rules: the spec owns every id.
- **[`docs/plan/mvp-plan.md`](docs/plan/mvp-plan.md)**: how the current MVP splits into slices.
- **[`docs/code-conventions.md`](docs/code-conventions.md)**: how code is written here.
- **[`rfc/`](rfc/README.md)**: proposals that change an invariant, a core rule, the setup file's shape or a public
  interface.

## Non-negotiables

The invariants **INV-1..8** (SPEC.md §2) hold in every MVP. Breaking one is a design decision, never a patch: raise
it in an issue or RFC first. The ones you meet first:

- **Determinism (INV-1).** Every random choice comes from a stream made from the season seed, the niche and the child
  number. Same seed and same inputs give the same fossil.
- **Train and promotion inputs stay apart (INV-2).** The search never reads the promotion set; only the promotion test
  does.
- **Gates first, score second (INV-3).** A candidate that fails a gate is out; only survivors are ranked.
- **Only an approved fossil acts (INV-4).** No candidate reaches real users without the owner's signed yes.
- **No feature before its MVP (P-2).** Don't add organs, language features or engine parts ahead of the plan.

## Writing code

- **Match surrounding code**: naming, comment density, idiom. No speculative abstractions, no stubs for later MVPs.
- **Comments explain *why*,** at the line they guard, once.
- **Tests** run without the network and with a fixed seed. A test that checks a search result also checks that a
  second run with the same seed gives the same result.

## Building

MVP 0 (Python 3.12+):

```bash
cd mvp0
uv venv && uv pip install -e '.[dev]'
uv run ruff check . && uv run ruff format --check .
uv run pytest
```

## Pull requests

- Branch from `main` and keep PRs focused.
- MVP work happens on an `mvpN-<name>` branch (`mvp0-python`). Once the MVP's exit criteria are met it is merged into
  `main` and its last commit is tagged `mvpN-verified`.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/) with the module as scope and the
  `AC-*` ids covered: `feat(sim): bot matches with a fixed seed (AC-M0-01, AC-M0-02)`. Spec-only edits use
  `docs(spec)`. Each commit is green on its own.
- PRs are rebase-merged after review with CI green.
- Add tests.

## Changing the design

- **An invariant, a core rule, the setup file's shape or a public interface** needs an accepted RFC first
  (`delivery/61` R-REL-09, `rfc/README.md`): Discussion, then an RFC PR, then implementation, tests and the spec
  update together.
- A new design choice inside the rules is recorded as a `D-n` in `reference/92`; an open one as a `Q-n`.
- Bug fixes, tests and documentation need no RFC.

## Using AI assistants

AI-assisted contributions are welcome. You are the author: you must understand every line you submit, be able to
explain it in review, and have run the build yourself. Say in the PR if a substantial part was generated.

Everything that applies to a contributor is in this file and in `docs/spec/`: there is nothing an assistant needs that
a human does not.

## License

By contributing you agree that your contribution is licensed under the [Apache License 2.0](LICENSE). There is no CLA.
