# Sporo — MVP Plan

The working plan: how each MVP breaks into slices. `docs/spec/delivery/62-roadmap.md` owns the MVP definitions and exit
criteria. This file holds what to build, never progress: status is read from git (`delivery/61` R-REL-04).

---

## 1. MVP 0 — Python test

**Goal:** learn whether the search can beat a human on a real problem (card-game balance) before any time goes into the
Rust engine. The game is Legends of Code and Magic 1.2 and the human is its designers, whose published card values are
the baseline (D-30). The problem is the first audience's own (`SPEC.md` §0), but MVP 0 serves no one outside the repo:
the game is built in.

Spec: `mvp0/30` (rules R-M0-01..17, AC-M0-01..22), with `engine/24` for every seeded path and `engine/23` R-SEA-06 and
R-SEA-09 for scoring and the promotion test. Branch: `mvp0-python`.
The decisions each slice builds from are recorded (`reference/92` D-30 to D-36). A design review still checks the
slice's brief against them before MVP0.1 (the LOCM engine and bots, D-30), MVP0.3 (the scoring formula, D-31, D-32),
MVP0.4 (niches and the seeding scheme end to end, D-33, D-34) and MVP0.5 (the promotion test's statistics, D-35): a
wrong call in any of them looks fine and makes every later fossil meaningless.

| Slice | Step(s) | Modules | Contents | Done when |
|---|---|---|---|---|
| MVP0.1 | setup, 1 | `config.py`, `streams.py`, `sim.py`, `body.py`, `locm/` | Vendor the LOCM 1.2 card list with its MIT license, source note and `NOTICE` entry (R-M0-14). Bring `examples/cardgame.toml` and the smoke test in line with `concept/12` §3 and load the file into frozen dataclasses. `streams.py`: the generator and key encodings (R-M0-16). The LOCM battle engine and the two bots (R-M0-03, R-M0-15): one match from a tuned card list, two decks, the first player and a match seed. Matches in worker processes (R-M0-13). `body.plan(input, senses)` applies the genes to the card list. Write `examples/baseline_cards.toml` from the card list. The parity test against `gym-locm`. | AC-M0-01..03, AC-M0-17..19, AC-M0-21 |
| MVP0.2 | 2 | `data/`, a generator under `sporo0/` | Generate deck sets and match pairings from fixed seeds: 30 train decks and 3 480 matches to `data/train/`, 60 promotion decks and 10 620 matches to `data/promotion/` (R-M0-04). A loader per set; the search's loader can open only `train`. Each pairing carries its match seed (R-M0-10). | AC-M0-04, AC-M0-05, AC-M0-15 |
| MVP0.3 | 3, 4 | `judge.py` | `must` gates first, as named checks. The three measures. The score of R-M0-05: gains over the baseline, weighted, with `scale` for a zero baseline. The baseline scored once on both sets and saved. | AC-M0-06, AC-M0-07 |
| MVP0.4 | 5, 6 | `search.py`, `cli.py` (`run`) | Season seeds and streams per (season seed, purpose, niche, child number). One pyribs `GridArchive` per niche, used as a store. Parents from the top 20% of the archive, mix from 2 parents, a 1% chance of mutation for each gene, 20 children for each niche, `[run] seasons`. The one proposal for a run. Fast mode. `sporo0 run`. All per R-M0-06. | AC-M0-08..10, AC-M0-16 |
| MVP0.5 | 7 | `judge.py` | The promotion test (R-M0-07), run once after the last season (R-M0-11). The promotion log and a recorded "no" (R-M0-17). | AC-M0-11, AC-M0-20, AC-M0-22 |
| MVP0.6 | 8 | `fossil.py`, `cli.py` | Write `fossils/<name>.toml` on a pass, in a fixed key order; a reader that round-trips it. | AC-M0-12 |
| MVP0.7 | 9 | `cli.py` (`why`, `diff`) | `why`: genes changed from the parents and from the baseline. `diff`: win rates and scores between two fossils. | AC-M0-13 |

No question blocks a slice: Q-1, Q-2, Q-10, Q-15, Q-16 and Q-17 are settled by D-30 to D-36.

**Exit:** AC-M0-14: a fossil from `sporo0 run` beats the published card values on the promotion set with the paired
test, and a second run with the same seed makes the same fossil, byte for byte. A failed test is recorded as a "no"
(R-M0-17, D-35).

## 2. MVP 1 — Rust engine, tune a fixed body (no AI)

**Goal:** let game designers tune numbers with their own simulator. Run the unchanged card setup and a game economy
through the same engine. Each must beat its baseline on fresh promotion inputs. No AI or live deployment.

Spec: `mvp1/31` (R-M1-01..07, AC-M1-01..38), `delivery/62` §1 and `reference/92` D-56..D-61. Branch: `mvp1-rust`.

**Layout** (see `docs/architecture/01-model-and-code.md` §4.1)

- Code in `engine/` forms one Cargo workspace with a committed `Cargo.lock`. The core is `sporo-core`. The domain
  crates are `sporo-plan`, `sporo-organs`, `sporo-judge` and `sporo-engine`.
- Adapters are `sporo-store-sqlite`, `sporo-store-fs`, `sporo-queue-mem`, `sporo-sandbox`, `sporo-habitat` and
  `sporo-grow`. The guest kit is `sporo-body-sdk`. Shared port tests live in `sporo-conformance`.
- The `sporo` CLI runs `sporo-worker` as a thread pool and spawns the `sporo-judge-runner` binary (D-59).
  `engine/templates/number-tuning/` holds the ready template and its pinned WASM.
- `sdk/python/` ships `sporo-sim`. Each habitat (`habitats/locm/` and `habitats/economy/`) supplies simulator
  code, cases, measures and a baseline. `examples/` holds `cardgame.toml`, `economy.toml` and their language
  Level 1 equivalents.

**RFC prerequisites**

- RFC 0002 is accepted (D-64 to D-68), before MVP1.3 and MVP1.4. It covers protocol v1, setup additions, the single
  manifest lookup rule, registered checks and
  measure thresholds, and a paper design of the economy. D-58 precedes MVP1.1.
- RFC 0003 is accepted (D-80 to D-82), before MVP1.15. It fixes the engine fossil, the bundle, when a run writes a
  fossil and what the store keeps for it.
- Accept a separate RFC for language Level 1 before MVP1.21, once both habitats exist (D-38).

| Slice | Modules | Contents | Done when |
|---|---|---|---|
| MVP1.1 | `engine/`, `sporo-core`, CI | Create the workspace and lockfile. Keep MVP 0 jobs. Add Rust fmt, clippy and tests plus SDK checks on Python 3.12 and 3.13 on Linux x86_64 and macOS arm64. Extend the local verification script. Add typed SHA-256, `hash_tuple`, RFC 8785 JSON, string seeds and large integers, and correctly rounded float parsing. Start L-1, L-2 and L-13. Extend the layering test in every slice. | AC-M1-01, AC-M1-03, AC-M1-32 |
| MVP1.2 | `sporo-core` | Add the gene model and order-independent genome hash. Derive season and stream keys, ChaCha20 words, bounded draws and shuffles per D-58. Pin vectors on both platforms. | AC-M1-01, AC-M1-02 |
| MVP1.3 | `sporo-plan`, `sporo` | Compile the unchanged MVP 0 TOML. Resolve `simulate` by the one manifest rule. Include manifest bytes in the plan hash. Add `sporo-project.toml` and `habitats/bot_matches.sim.toml`. Check the versioned plan IR. Add line numbers, stable codes, `plan show` and `explain`. | AC-M1-11, AC-M1-36 |
| MVP1.4 | `sporo-habitat`, `sdk/python/`, `sporo habitat check` | Implement protocol v1 and `ProcessSimulator`. Hash the handshake language, language version and SDK version into SimId settings. Send numbers once, then seeded batches. Re-canonicalize replies. Implement `summarize` and `measure` with unit records and index vectors (D-56). Test good and bad fixtures, measures twice in fresh processes and D-61 timeouts. | AC-M1-04, AC-M1-05, AC-M1-06, AC-M1-31, AC-M1-32, AC-M1-36 |
| MVP1.5 | `sporo-store-sqlite`, `sporo-store-fs`, `sporo-queue-mem`, `sporo-conformance` | Build the `engine/21` tables, decisions log and hash-only store access. Write blobs before rows, insert if missing and fence stale attempts. Test the ports, expiry and mark and sweep. Persist unit records. | AC-M1-12, AC-M1-13, AC-M1-35, AC-M1-36 |
| MVP1.6 | `sporo inputs import --split` | Import JSONL with fixed splits and stored seeds. Refuse a case or unit shared between train and promotion. | AC-M1-29 |
| MVP1.7 | `habitats/locm/` | Wrap unchanged `sporo0.sim`, `sporo0.streams` and `sporo0.locm`. List all three in SimId. Import train cases and the spent promotion log. Generate a fresh promotion set. Summarize per deck and compare winner and turns with `sporo0`. | AC-M1-07, AC-M1-30 |
| MVP1.8 | `sporo-sandbox` | Pin Wasmtime settings (R-DET-07), check imports, classify errors and retry epoch stops. Keep compiled code in memory only (D-59). | AC-M1-08, AC-M1-09 |
| MVP1.9 | `sporo-body-sdk`, `sporo-grow`, `templates/number-tuning/` | Ship the manifest, one WIT world, parameter road, host trace and `template test`. Commit the `.wasm`, pin its hash, toolchain and exact Wasmtime version, and compare a CI rebuild. Run the baseline genome through the same template. | AC-M1-10, AC-M1-34, AC-M1-36 |
| MVP1.10 | `sporo-judge` | Register habitat checks and a measure-threshold `must`. Gate non-finite measures. Rank only `Survivor` values. Store the baseline once, normalize and break ties. Check ≥20 units per stratum and ≥60 total at plan check. Bootstrap paired unit records with engine-drawn indices. | AC-M1-14, AC-M1-15, AC-M1-33, AC-M1-34 |
| MVP1.11 | `sporo-organs` | Add seed/grow, thrive, population, breed and niche archives. Use MVP 0 search defaults and D-58 streams. Draw integer mutation steps uniformly in `1..=S`, `S = max(1, range·pct/100)`, and clamp to bounds. Save organ state by hash. | AC-M1-16, AC-M1-36 |
| MVP1.12 | `sporo-engine` | Drive the season state machine by compare-and-set. Plan keyed jobs and test kill-and-resume at every step. | AC-M1-17, AC-M1-35 |
| MVP1.13 | `sporo-worker`, `sporo run` | Run the worker pool and fast mode. Recheck a sample each season in a fresh process. Stop and log divergence. Limit writes to the store and proposed fossil. | AC-M1-17, AC-M1-18, AC-M1-31, AC-M1-34, AC-M1-37 |
| MVP1.14 | `sporo-judge-runner`, vault | Spawn the binary with sole access to `PromotionCap`. Isolate its simulator directory. Store the resample matrix, count every test, enforce test keys and close tested runs to more seasons. | AC-M1-15, AC-M1-19, AC-M1-30 |
| MVP1.15 | fossil and bundle | Implement RFC 0003. Include MeasureId, SimId, guarantee, template hash, pins and versions. Add `sporo fossil check` and `sporo fossil export`. Round-trip the bundle and test the proposed fossil write. | AC-M1-20, AC-M1-37 |
| MVP1.16 | `sporo-engine` replay | Replay a stored season from the stores and decisions log without rebuilding or calling the simulator or measures. Refuse a different engine version. | AC-M1-21 |
| MVP1.17 | `sporo why`, `diff`, `debug` | Explain a decision from its trace, compare behaviour and debug one case. Hide promotion details. | AC-M1-22 |
| MVP1.18 | measurements, card run, CI | Commit D-40 constants with host and path removed. Derive defaults, run the long card setup (100 seasons, D-89; 120 train decks, D-87; 300 promotion decks, D-91) with one and four workers in a separate CI workflow started by hand and compare a short golden run on every runner. | AC-M1-11, AC-M1-23, AC-M1-24, AC-M1-28 |
| MVP1.19 | template manifest, `habitats/economy/` design | First add the economy's kinds and genes to the number-tuning manifest in a commit of its own. Then build the Particle Clicker simulator, sets and comparators (D-88) and pass the pilot. Freeze the player model, measures, targets, gates, baseline and promotion generator with hashes in one commit before any search. | AC-M1-38 |
| MVP1.20 | `habitats/economy/`, `examples/economy.toml` | Use only the protocol and SDK. Check that no engine source names a game. Beat the frozen baseline and report its raw measures, the heuristic and the best of N random genomes on the same budget. | AC-M1-25 |
| MVP1.21 | `sporo-plan`, `examples/`, `CHANGELOG.md` | Add language Level 1 under its RFC. Compile both examples to the same plans as TOML. Publish the changelog for SemVer 0.1.0. | AC-M1-26, AC-M1-27 |

For a criterion shared across slices, test the part introduced by each slice. For example, MVP1.3 checks
compilation of the card setup and MVP1.18 checks the run itself.

**Card search in CI (MVP1.18).** The search runs on GitHub's standard Linux runners, outside the checks of each push.
It runs `examples/cardgame_long.toml` (D-89) on the wide train set (D-87). Then the winner is scored on scratch decks, and the
owner decides on the promotion test.

- Start it by hand (`workflow_dispatch`). GitHub offers that only once the workflow file is on `main`; before that, start it
  by a push to a branch kept for it.
- Run one job with one worker and one with four. A last job compares elites, scores and organ states byte for byte.
- Pin the exact Python version, which is part of SimId (D-66).
- Upload each job's store, also when the job fails or runs out of time, so that a later job or a local run can resume it.
- Never run the promotion test there. It spends the set (D-60) and a runner's disk is discarded. Run it once on the
  downloaded store and keep that store.

**Model:** opus/high for MVP1.1, MVP1.2, MVP1.4, MVP1.6, MVP1.8, MVP1.10, MVP1.11, MVP1.12, MVP1.13, MVP1.14,
MVP1.15, MVP1.16 and MVP1.19. Use sonnet/medium for the rest. Review MVP1.5 at high.

**Exit:** the unchanged card file including niches runs (AC-M1-11). A stored season replays (AC-M1-21).
Real measurements set the defaults (AC-M1-23). Cards and the economy beat their baselines (AC-M1-24, AC-M1-25)
using only the habitat contract for the second simulator. Language Level 1 is outside the exit criteria.

## 3. MVP 2 — AI writes helpers

Not yet sliced. Scope: `delivery/62` §1. First serves developers and researchers who evolve code with an AI.

## 4. MVP 3 — Many good answers

Not yet sliced. Scope: `delivery/62` §1. First serves teachers and learners.
