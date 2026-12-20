# Sporo — MVP Plan

What each MVP builds and when it is done. This file holds what to build, never progress: status is read from git (the
`mvpN-<name>` branch, its slice commits and the `mvpN-verified` tag).

Each MVP is useful on its own, and the first two need no AI. The first demo is chosen so Sporo can win: card-game
balance, where the baseline is hand-tuned numbers.

## MVP 0 — Python test

**Question:** can the search beat a human on a real problem, before any time goes into the Rust engine?

**Scope:** a TOML setup file, a plain Python `plan(input, senses)` body, pyribs archives for niches, a season loop
with fast mode, and a fossil saved as a TOML file in git. Train and promotion inputs are kept apart from day one.

| Step | Module | Contents |
|---|---|---|
| 1 | `sim.py` | Bot matches that take card numbers and decks and return win rates, with a random generator made only from the given seed. |
| 2 | `data/` | Sets of decks and matches: most in `data/train/`, some in `data/promotion/`. The search never reads the promotion set. |
| 3 | `judge.py` | Score the hand-tuned numbers (`examples/baseline_cards.toml`) once on both sets and save the result. |
| 4 | `judge.py` | Check the `must` lines first; then divide each `thrive` line by the baseline's value, apply the weights and add them up. |
| 5 | `search.py` | Seasons with `season_seed = hash(project_seed, season_no)`, one pyribs archive per niche, parents from the top 20%, genes mixed from two parents, 3% mutation. Every random choice comes from a stream made from the season seed, the niche and the child number. |
| 6 | `search.py`, `cli.py` | Fast mode: many seasons back-to-back on the saved data. |
| 7 | `judge.py` | Promotion test: the best of each niche against the baseline, input by input on the promotion set, with a paired sign test or bootstrap at a set confidence and minimum gain. |
| 8 | `fossil.py` | On a pass, write a fossil TOML file (genes, scores, baseline scores, season seed, parents, versions) and commit it. |
| 9 | `cli.py` | `why` (which genes changed from the parents and the baseline) and `diff` (win rates and scores between two fossils). |

**Exit:** a fossil beats the hand-tuned numbers on the promotion set with the paired test, and a second run with the
same seed makes the same fossil.

## MVP 1 — Rust engine, tune a fixed body (no AI)

Level 1 of the setup language, the body-template kit, a WASM sandbox (Wasmtime) with fuel and memory limits, the judge
with gates, normalized scores and a baseline, SQLite and a blob folder, seeds, a decisions log and replay, `breed`,
fossil bundles, and `sporo run`, `why`, `diff`, `debug`. Tested on game balance and data cleaning. The MVP 0 TOML setup
file keeps working until the language is ready.

## MVP 2 — AI writes helpers

The code gene (Rust only), a build sandbox, an AI proposer with a cache and cost caps, `pain` as tests, the owner
inbox and the promotion test. Signing, the approval chain, the runtime library and shadow runs come in when a real
user exists.

## MVP 3 — Many good answers

`niches`, `temperature`, `sleep`, and learner mode, where every automatic change becomes a question.

## Later

`trail`, `field`, `immune`, `metabolism`, `herd`, Python candidates, workers on many machines and a web dashboard.

Not in any MVP: live self-change. Every live change waits for the owner's yes.
