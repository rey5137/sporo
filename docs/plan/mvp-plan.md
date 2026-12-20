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

Not yet sliced (`delivery/62` R-RDM-03). Scope: `delivery/62` §1. This is the first MVP that serves game designers:
their own simulator plugs in (`concept/10` §6). Decided: the owner's simulator process and its protocol (D-29), a
number-tuning template (D-17), a game economy as the second habitat (D-18), the niche archive in MVP 1 (D-19).

## 3. MVP 2 — AI writes helpers

Not yet sliced. Scope: `delivery/62` §1. First serves developers and researchers who evolve code with an AI.

## 4. MVP 3 — Many good answers

Not yet sliced. Scope: `delivery/62` §1. First serves teachers and learners.
