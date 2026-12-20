# 30 — MVP 0: the Python Test

**Covers:** what MVP 0 builds, its folder layout, its setup file, its nine steps as rules, the MVP 0 form of the
general rules, and the acceptance criteria each step must meet.
**Read when:** working on anything under `mvp0/`.
**Owns:** `R-M0-*`, `AC-M0-*`. Slices are in `docs/plan/mvp-plan.md` §1.

---

## 1. The question

MVP 0 is a small Python test. It answers one question before any time goes into the Rust engine: can the search beat a
human on a real problem? The problem is card-game balance (`concept/13` §2); the baseline is hand-tuned card numbers
(P-3, D-13).

The problem is the first audience's own (`SPEC.md` §0): a designer who tunes card numbers by hand. MVP 0 does not serve
that designer yet, because the game is built in. Its simulator is the first example of the habitat contract
(`concept/10` §6), which adds no rule to MVP 0.

In MVP 0 the body is a plain Python function `plan(input, senses) -> output` steered by the genes, the niche archive is
pyribs, the setup file is TOML (`concept/12` §3), and a fossil is a TOML file in git. There is no sandbox, no AI, no
database and no organ beyond `thrive`, `breed` and `niches` (P-2).

## 2. Layout

**R-M0-01** `MVP0` The package lives under `mvp0/`:

```
mvp0/
  pyproject.toml         # Python 3.12+, pyribs, tomli-w
  sporo0/
    config.py            # reads the TOML setup file
    sim.py               # the habitat: bot matches with a fixed seed
    body.py              # plan(input, senses) for card-game balance
    judge.py             # gates, normalized scores, baseline, paired test
    search.py            # seasons, breed, mutate, pyribs archive per niche
    fossil.py            # writes and reads fossil TOML files
    cli.py               # sporo0 run | why | diff
  examples/
    cardgame.toml        # the setup file
    baseline_cards.toml  # the hand-tuned numbers
  data/
    train/               # inputs the search may use
    promotion/           # inputs used only to decide a fossil
  fossils/               # one TOML file per fossil, kept in git
  runs/                  # scratch runs, ignored by git
  tests/
```

The input generator and the two loaders of step 2 get their own module under `sporo0/`, named when that slice is
planned.

## 3. Steps

**R-M0-02** `MVP0` **Setup file.** `config.py` reads the setup file it is given (`examples/cardgame.toml`) into frozen
dataclasses. It accepts only the tables and keys of `concept/12` §3. An unknown table or key, a missing key or a value
of the wrong type is refused with an error naming the table and the key (R-LANG-04).

**R-M0-03** `MVP0` **Step 1, simulator.** Bot matches take card numbers and two decks and return win rates. Decks are
tagged by play style (fast, slow, combo), which is the niche. Every random choice comes from a generator made only from
the given seed. `body.plan(input, senses)` applies the genes to the card list. The game's rules, the hand-tuned
baseline numbers, and what `plan` takes as input and returns are open (Q-1).

**R-M0-04** `MVP0` **Step 2, inputs.** Sets of decks and match pairings are generated from a fixed seed. Most go to
`data/train/`, some to `data/promotion/`. The two sets share no deck and no pairing. The search's loader can open only
`train`, and no module the search imports reads `promotion` (INV-2).

**R-M0-10** `MVP0` **One seed per match.** Each pairing in an input file carries its own match seed, and a match's
random choices come only from that seed. So every candidate and the baseline play the same matches: the baseline can be
scored once (R-M0-05), an elite's score does not change from season to season, and the paired test compares like with
like (R-M0-07). The season seed feeds the search only, never the simulator.

**R-M0-05** `MVP0` **Steps 3 and 4, baseline and judge.** The hand-tuned card numbers are scored once on both sets and
the result is saved. The judge checks the `must` lines first; a candidate that fails one is out, never scored low
(INV-3). Then each `thrive` line (`distance_from_50pct_win_rate`, `changes_from_current_cards`, `decks_played`) is
divided by the baseline's value, weighted and summed (R-SEA-06). The search divides by the baseline's train values
only; the baseline's promotion values are read only by the promotion test. What `decks_played` measures without real
players is open (Q-2). The formula itself has open points (Q-16): how `less` and `more` lines combine into one number, a
baseline value of zero (`changes_from_current_cards` is always zero for the baseline), and how a `must` line written as
a sentence is checked.

**R-M0-06** `MVP0` **Steps 5 and 6, search and fast mode.** For each season, `season_seed = sha256(project_seed,
season_no)`. One seeded pyribs archive per niche. Parents from the top 20%, genes mixed from two parents, 3% mutation,
population 20. Every random choice comes from a stream made from the season seed, the purpose, the niche and the child
number (`engine/24` R-DET-02). Fast mode runs many seasons back-to-back on the train data; `sporo0 run` starts it. Open
before this step is built: what a niche holds when the candidate is one set of card numbers (Q-15), and the search's
details: the first population, what "top 20%" and "3% mutation" mean exactly, the number of seasons, and the byte
encoding of the seed derivation (Q-17).

**R-M0-07** `MVP0` **Step 7, promotion test.** For the best of each niche, compare it with the baseline input by input
on the promotion set, using a paired sign test or bootstrap with a set confidence and a minimum gain (R-SEA-09). The
choice, the confidence, the minimum gain and the set size are recorded as a decision before the slice is built (Q-10).

**R-M0-11** `MVP0` **The promotion set is used once per run.** The promotion test runs after the last season of a
`sporo0 run`, never during the search, and nothing it reads or returns reaches a later season (INV-2, D-4). Any random
choice the test makes (a bootstrap's resampling) comes from a stream made from the project seed (R-DET-02).

**R-M0-08** `MVP0` **Step 8, fossil.** On a pass, write `fossils/<name>.toml`: genes, scores, baseline scores, the
promotion test's result, project seed, season number, season seed, niche, parents, the SHA-256 of the setup file, of
the baseline file and of each input set (R-DET-01), and the versions of `sporo0` and its libraries. The file is written
in a fixed key order so the same fossil is the same bytes. The name and the content come only from those values: no
date, time, host name or path (INV-1). `sporo0` writes the file; a person commits it (R-REL-07).

**R-M0-09** `MVP0` **Step 9, `why` and `diff`.** `sporo0 why` shows which genes changed from the parents and from the
baseline. `sporo0 diff` shows how win rates and scores changed between two fossils.

## 4. Acceptance criteria

| ID | Step | Criterion |
|---|---|---|
| **AC-M0-01** | 1 | The same seed gives the same win rates twice; different seeds give different win rates. |
| **AC-M0-02** | 1 | A deliberately strong card raises the win rate of the decks that hold it by more than a threshold the test states with its seed and match count (R-QA-04). |
| **AC-M0-03** | setup | `examples/cardgame.toml` round-trips into the dataclasses; an unknown table or key, a missing key, a wrong type and a missing baseline are each refused naming the table and key. |
| **AC-M0-04** | 2 | Regenerating the inputs with the same seed gives byte-identical files. |
| **AC-M0-05** | 2 | The search's loader refuses `data/promotion/`. |
| **AC-M0-06** | 3, 4 | The baseline scores exactly 1.0 per `thrive` line against itself (a line whose baseline value is zero as Q-16 settles); saved baseline scores reload equal. |
| **AC-M0-07** | 4 | A candidate failing a `must` line is dropped, not ranked. |
| **AC-M0-08** | 5 | Two runs with the same seed, in two separate processes with different `PYTHONHASHSEED` values, give identical archives after N seasons. |
| **AC-M0-09** | 5 | Changing one niche's stream does not change another niche's children. |
| **AC-M0-10** | 6 | Fast mode ends a short run with a best train score strictly better than the baseline's; the test states its seed and season count (R-QA-04). |
| **AC-M0-11** | 7 | A known-better candidate passes; the baseline against itself fails; a gain under the minimum fails. |
| **AC-M0-12** | 8 | A fossil written then read is equal; a fossil replays to the same scores from its genes and the inputs its hashes name; a changed input file is refused; the file holds no date, time, host name or path. |
| **AC-M0-13** | 9 | `why` and `diff` give the expected output on two fixture fossils. |
| **AC-M0-14** | exit | A fossil from `sporo0 run` beats the hand-tuned numbers on the promotion set with the paired test, and a second run with the same seed makes the same fossil, byte for byte. |
| **AC-M0-15** | 2 | No deck, pairing or match seed appears in both `data/train/` and `data/promotion/`. |
| **AC-M0-16** | 5 | A search run completes with `data/promotion/` removed, and gives the same archives as with it present. |

## 5. The MVP 0 form of the general rules

**R-M0-12** `MVP0` Some rules tagged `MVP0` in other files name parts built later. MVP 0 builds only the form below, and
nothing else from those rules (P-2).

| Rule | MVP 0 form |
|---|---|
| R-CORE-02, `grow` | `body.py` binds the genes to the one fixed `plan` function. There is no grow step and no template. |
| R-CORE-03, INV-5, senses | No organ feeds the senses. The snapshot holds only the seed, and `plan` is a pure function of its input, its senses and its genes. |
| R-CORE-06, gates | The gates are the `must` lines and an error raised by `plan`. No sandbox limit, pain test or sleep check exists. |
| R-SEA-02, start | Derive the season seed. The input set is the train set, fixed for the whole run. No organ state is loaded. |
| R-SEA-03, birth | Children come from breeding only; whether some come fresh from the seed is part of Q-17. |
| R-SEA-06, keep | The archive of each niche decides what is kept. All candidates have the same size, so a tie goes to the smaller genome hash. |
| R-SEA-09, R-SEC-04, promotion test | One process. The wall is the loader (AC-M0-05, AC-M0-16). There is no live fossil and no shadow. |
| R-DET-01, INV-8, names by hash | Genes, input sets, the setup file and the baseline file are hashed with SHA-256 over their bytes on disk, and the fossil records the hashes (R-M0-08). There is no blob store. |
| R-DET-09, canonical output | No canonical JSON. Files that are compared are TOML in a fixed key order with one number format (CC-DET-04). |
| R-ORG-06, mutation | No temperature: the mutation rate is the fixed `mutate_pct`. |
| R-ORG-22, fossil | One TOML file holds everything; nothing sits outside it. |

Then MVP 1 starts: the Rust engine with Wasmtime, the sandbox and Level 1 of the language. The MVP 0 TOML setup file
keeps working until the language is ready (`delivery/62`).
