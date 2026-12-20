# 61 — Repository, Release and Governance

**Covers:** the repo layout, branches and commits, how progress is read from git, the RFC process, releases and the
license.
**Read when:** creating a branch, committing, merging an MVP, or changing a rule, interface or the setup file's shape.
**Owns:** `R-REL-*`.

---

## 1. Layout

**R-REL-01** `MVP0` The repo holds `docs/spec/` (this tree), `docs/plan/` (the working plan), `docs/code-conventions.md`,
`rfc/`, and one folder per implementation: `mvp0/` (Python). The Rust engine gets its own top-level folder in MVP 1;
`mvp0/` stays as the reference test.

**R-REL-02** `MVP0` Nothing for a later MVP is scaffolded early: no empty module, stub or folder for work the plan has
not reached (P-2).

## 2. Branches and commits

**R-REL-03** `MVP0` Never commit to `main`. MVP work happens on an `mvpN-<name>` branch (`mvp0-python`); other work on
`spec/<topic>`, `fix/<topic>` or `docs/<topic>`.

**R-REL-04** `MVP0` **Progress is read from git, never from a tracker file.** An MVP is in progress while its
`mvpN-<name>` branch exists unmerged, and done when its last commit is tagged `mvpN-verified` on `main`. The spec and
the plan hold what to build, never progress: no checkboxes, status columns or work logs.

**R-REL-05** `MVP0` One green commit per slice, a Conventional Commit with the module as scope and the `AC-*` ids it
covers: `feat(sim): bot matches with a fixed seed (AC-M0-01, AC-M0-02)`. Spec-only edits use `docs(spec)`.

**R-REL-06** `MVP0` At an MVP's exit, the branch is merged to `main` through a pull request, rebase-merged with CI green
after review, and the last commit is tagged `mvpN-verified`.

**R-REL-07** `MVP0` Fossils committed to git are data, not code: a fossil commit changes nothing else (`mvp0/30`
R-M0-08).

## 3. Changing the design

**R-REL-08** `MVP0` If code and spec disagree, or the spec is silent, the spec is fixed first (P-1). A new design choice
becomes a `D-n`, an open one a `Q-n` (`reference/92`).

**R-REL-09** `MVP0` A change to an invariant (`INV-*`), a core rule, the setup file's shape, or a public interface (the
body interface, the fossil format, the runtime API, the CLI) needs an accepted RFC first: a Discussion, then an RFC
pull request (`rfc/0000-template.md`), then implementation, tests and the spec update together. Bug fixes, tests and
documentation need no RFC.

## 4. Releases and license

**R-REL-10** `MVP1` Versions follow SemVer; anything may change in a `0.x` release. `CHANGELOG.md` follows Keep a
Changelog. A fossil records the Sporo version that made it (`engine/22` §4).

**R-REL-11** `MVP0` Apache-2.0 for code and documentation, one `LICENSE` file at the root. Contributions are accepted
under the same license; there is no CLA.
