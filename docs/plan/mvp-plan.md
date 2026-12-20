# Sporo — MVP Plan

The working plan: how each MVP breaks into slices. `docs/spec/delivery/62-roadmap.md` owns the MVP definitions and exit
criteria. This file holds what to build, never progress: status is read from git (`delivery/61` R-REL-04).

---

## 1. MVP 0 — Python test

**Goal:** learn whether the search can beat a human on a real problem (card-game balance) before any time goes into
the Rust engine. The problem is the first audience's own (`SPEC.md` §0), but MVP 0 serves no one outside the repo: the
game is built in.

Spec: `mvp0/30` (rules R-M0-01..12, AC-M0-01..16), with `engine/24` for every seeded path and `engine/23` R-SEA-06 and
R-SEA-09 for scoring and the promotion test. Branch: `mvp0-python`.
A design review is required before MVP0.1 (the game's rules and the simulator, Q-1), MVP0.3 (the scoring formula,
Q-16), MVP0.4 (niches and the seeding scheme end to end, Q-15, Q-17) and MVP0.5 (the promotion test's statistics,
Q-10): a wrong call in any of them looks fine and makes every later fossil meaningless.

| Slice | Step(s) | Modules | Contents | Done when |
|---|---|---|---|---|
| MVP0.1 | setup, 1 | `config.py`, `sim.py`, `body.py` | Load `examples/cardgame.toml` into frozen dataclasses. A small card game: a card list (attack, cost), decks tagged by play style, bot matches that take card numbers and two decks and return a win rate, one generator made only from the given seed. `body.plan(input, senses)` applies the genes to the card list. Fill `examples/baseline_cards.toml` with the hand-tuned numbers. | AC-M0-01..03 |
| MVP0.2 | 2 | `data/`, a generator under `sporo0/` | Generate deck sets and match pairings from a fixed seed; most to `data/train/`, some to `data/promotion/` (ratio decided in the brief). A loader per set; the search's loader can open only `train`. Each pairing carries its match seed (R-M0-10). | AC-M0-04, AC-M0-05, AC-M0-15 |
| MVP0.3 | 3, 4 | `judge.py` | `must` gates first. The three measures. Each `thrive` line divided by the baseline's value, weighted and summed. The baseline scored once on both sets and saved. | AC-M0-06, AC-M0-07 |
| MVP0.4 | 5, 6 | `search.py`, `cli.py` (`run`) | Season seeds and streams per (season seed, niche, child number). One seeded pyribs archive per niche. Parents from the top 20%, mix from 2 parents, 3% mutation, population 20. Fast mode. `sporo0 run`. | AC-M0-08..10, AC-M0-16 |
| MVP0.5 | 7 | `judge.py` | The promotion test, per the decision that settles Q-10, run once after the last season (R-M0-11). | AC-M0-11 |
| MVP0.6 | 8 | `fossil.py`, `cli.py` | Write `fossils/<name>.toml` on a pass, in a fixed key order; a reader that round-trips it. | AC-M0-12 |
| MVP0.7 | 9 | `cli.py` (`why`, `diff`) | `why`: genes changed from the parents and from the baseline. `diff`: win rates and scores between two fossils. | AC-M0-13 |

Each question is settled and recorded as a `D-n` before its slice starts. Before MVP0.1: Q-1. Before MVP0.3: Q-2 and
Q-16. Before MVP0.4: Q-15 and Q-17. Before MVP0.5: Q-10.

**Exit:** AC-M0-14: a fossil from `sporo0 run` beats the hand-tuned numbers on the promotion set with the paired test,
and a second run with the same seed makes the same fossil, byte for byte.

## 2. MVP 1 — Rust engine, tune a fixed body (no AI)

Not yet sliced (`delivery/62` R-RDM-03). Scope: `delivery/62` §1. This is the first MVP that serves game designers:
their own simulator plugs in (`concept/10` §6). Decided: the owner's simulator process and its protocol (D-29), a
number-tuning template (D-17), a game economy as the second habitat (D-18), the niche archive in MVP 1 (D-19).

## 3. MVP 2 — AI writes helpers

Not yet sliced. Scope: `delivery/62` §1. First serves developers and researchers who evolve code with an AI.

## 4. MVP 3 — Many good answers

Not yet sliced. Scope: `delivery/62` §1. First serves teachers and learners.
