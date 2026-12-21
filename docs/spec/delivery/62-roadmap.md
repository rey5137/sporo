# 62 — Roadmap

**Covers:** the MVP order, what each MVP includes and leaves out, and its exit criteria.
**Read when:** planning work, or deciding whether something belongs in the current MVP.
**Owns:** `R-RDM-*`. Slice breakdowns are in `docs/plan/mvp-plan.md`; progress is read from git (`delivery/61`
R-REL-04).

---

## 1. The order

Each MVP is useful on its own, and the first two need no AI. The first demo is chosen so Sporo can win: card-game
balance, where the baseline is the published, designer-tuned card values of an existing game (D-13, D-30). Routing
against OR-Tools stays as an honest stretch test that Sporo may lose.

The order also follows the audiences of `SPEC.md` §0 (P-8, D-16). An audience is served when a person outside this repo
can bring their own habitat and get a fossil.

| MVP | Audience it first serves |
|---|---|
| MVP 0 | none outside the repo; it tests the search on audience 1's problem with a built-in game |
| MVP 1 | 1, game designers who can code: their own simulator plugs in (`concept/10` §6) |
| MVP 2 | 2, developers and researchers who evolve code with an AI |
| MVP 3 | 4, teachers and learners; audience 1 gets `temperature` and `sleep` |
| Later | 3, performance and ops engineers (shadow and signing); developers of apps built on Sporo |

| MVP | Contents | Exit criteria (MVP 2 and later: drafts, settled by R-RDM-03) |
|---|---|---|
| **MVP 0: Python test** | a TOML setup file, a plain Python `plan(input, senses)` body, pyribs archives for niches, a season loop with fast mode, a promotion test, a fossil TOML file in git, `sporo0 run`, `why`, `diff`; train and promotion inputs apart from day one (`mvp0/30`) | AC-M0-01..22: a fossil beats the published card values on the promotion set with the paired test, and a second run with the same seed makes the same fossil; a failed test is a recorded "no" (D-35) |
| **MVP 1: Rust engine, tune a fixed body (no AI)** | language Level 1 under its own RFC after both habitats (TOML still read), the template kit and manifest, a ready number-tuning template (D-17), the simulator protocol, a Python SDK and `sporo habitat check` (D-29), the niche archive (D-19), the WASM sandbox with fuel and memory limits, the judge with gates, normalized scores and a baseline, SQLite and a blob folder, an in-memory queue, seeds, the decisions log and replay, `breed`, fossil bundles, `sporo run`, `why`, `diff`, `debug` | The unchanged MVP 0 file runs with niches (AC-M1-11). A stored season replays to the same winners (AC-M1-21). Measured job and worker sizes set defaults (AC-M1-23). Cards beat published values with identical results across worker counts (AC-M1-24). The economy uses only the habitat contract and beats its frozen baseline (AC-M1-25). |
| **MVP 2: AI writes helpers** | the code gene (Rust only), the build microVM, the async AI proposer with cache and caps, `pain` as tests, the owner inbox, the promotion test in the judge's private runner | an AI-written helper wins through every gate; replay never calls the AI; the monthly cap holds |
| **MVP 3: many good answers** | one fossil kept and proposed per niche, `temperature`, `sleep`, learner mode Levels 1 and 2 with `sporo step` and a learner policy | a learner who changed nothing sees the same program; sleep proposes a simpler child that passes every gate |
| **Later** | `trail`, the `field` library, `immune`, `metabolism`, `herd`, Python candidates, signing, approvals, the runtime library and shadow (with a real user), workers on many machines, a web dashboard | — |

**R-RDM-01** `MVP0` Build in this order. Never skip an MVP's exit criteria, and never start an MVP before the previous
one is tagged `mvpN-verified` and the maintainer approved it.

**R-RDM-02** `MVP0` Not in any MVP: live self-change. Every live change waits for the owner's yes (INV-4).

**R-RDM-03** `MVP0` An MVP's `AC-*` rows and slice table are written when it is planned, before its first slice. Its
exit criteria above are then restated as `AC-*` ids.

**R-RDM-04** `Later` Signing, the approval chain, the runtime library and shadow come in when a real user exists,
because shadow needs real traffic.

**R-RDM-05** `MVP0` Test habitats and worked examples are chosen in the audience order of `SPEC.md` §0. A habitat that
serves only a lower row is never an exit criterion of an MVP that first serves a higher row (P-8).

## 2. Kept short on purpose

`trail`, `field`, `herd`, `immune`, `energy` and `metabolism`, settings tuning and apps built on Sporo are Later. Their
rules stay in the tree so earlier work does not contradict them. An implementer of MVP 0 to MVP 3 reads none of them
(`SPEC.md` §1, status tags).
