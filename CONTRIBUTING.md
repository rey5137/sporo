# Contributing

Thanks for helping. Sporo is in **early development**: MVP 0 (`mvp0/`, Python) is the first build, and the plan is in
[`docs/plan/mvp-plan.md`](docs/plan/mvp-plan.md). Questions, design feedback and typo fixes are welcome now.

Questions and ideas go to GitHub Discussions; bugs and tasks to Issues.

---

## Finding your way around

- **[`docs/overview.md`](docs/overview.md)**: what Sporo is, its core rules and its words (candidate, gene, body,
  season, niche, fossil).
- **[`docs/plan/mvp-plan.md`](docs/plan/mvp-plan.md)**: the MVP order and what each MVP must show. It holds what to
  build, never progress: status is read from git (branches and `mvpN-verified` tags).
- **[`docs/code-conventions.md`](docs/code-conventions.md)**: how code is written here.
- **[`rfc/`](rfc/README.md)**: proposals that change a core rule, the setup file's shape or a public interface.

## Non-negotiables

These hold in every MVP. Breaking one is a design decision, never a patch: raise it in an issue or RFC first.

- **Determinism.** Every random choice comes from a stream made from the project seed (the season seed, the niche and
  the child number). Same seed and same inputs give the same fossil, on any machine.
- **Train and promotion inputs stay apart.** The search never reads the promotion set; only the promotion test does.
- **Gates first, score second.** A candidate that fails a gate is out; only survivors are ranked.
- **Only a fossil acts.** No candidate reaches real users without the owner's signed yes.
- **Store every AI answer before using it** (from MVP 2), so a run can be replayed without calling the AI again.
- **No feature before its MVP.** Don't add organs, language features or engine parts ahead of the plan.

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
- MVP work happens on an `mvpN-<name>` branch (`mvp0-search`). Once the MVP's exit criteria are met it is merged into
  `main` and its last commit is tagged `mvpN-verified`.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/) with the module as scope:
  `feat(sim): bot matches with a fixed seed`. Each commit is green on its own.
- PRs are rebase-merged after review with CI green.
- Add tests.

## Changing the design

- **A core rule, the setup file's shape or a public interface** needs an accepted RFC first (`rfc/README.md`):
  Discussion, then an RFC PR, then implementation, tests and docs together.
- Bug fixes, tests and documentation need no RFC.

## Using AI assistants

AI-assisted contributions are welcome. You are the author: you must understand every line you submit, be able to
explain it in review, and have run the build yourself. Say in the PR if a substantial part was generated.

Everything that applies to a contributor is in this file and in `docs/`: there is nothing an assistant needs that a
human does not.

## License

By contributing you agree that your contribution is licensed under the [Apache License 2.0](LICENSE). There is no CLA.
