# 90 — Glossary

**Covers:** the words this spec uses, and the plain twin of each nature word.
**Read when:** a word is unclear, or you are naming something user-facing.
**Owns:** nothing.

---

## 1. Words

| Word | Meaning | Owner |
|---|---|---|
| App built on Sporo | a product a developer makes for people who cannot code (a café, a shop); its developer is the owner | `SPEC.md` §0 |
| Baseline | the ordinary way a habitat must beat (a game's published or hand-tuned numbers, a solver, default settings); scores are divided by its value | `concept/11` §3 |
| Blob store | files named by the SHA-256 of their bytes | `engine/21` |
| Body | the program built from the genes: a Python function in MVP 0, a WASM component from MVP 1 | `concept/10` R-CORE-01 |
| Body template | the program skeleton for one kind of problem, with a manifest of the genes it reads | `engine/20` §2 |
| Candidate | one program in the contest: genes and a body | `concept/10` R-CORE-01 |
| Code gene | a gene whose value is source text, compiled into a helper slot (MVP 2) | `engine/20` R-ARC-03 |
| Decisions log | the rows that record every choice that is not pure, so replay never decides again | `engine/24` R-DET-04 |
| Fast mode | seasons back-to-back on saved data | `engine/23` R-SEA-10 |
| Fossil | a frozen winner: its body, genes, seed, parents and scores, so it runs and replays the same way | `engine/22` §4 |
| Fossil bed | where `metabolism` puts away unused code; nothing is deleted | `concept/11` §9 |
| Gate | a pass or fail check a candidate must pass before it is ranked | INV-3 |
| Gene | one value the search may change, with its range | `concept/12` R-LANG-05 |
| Genome | one candidate's full set of genes | `engine/22` §2 |
| Grow | the only way from genes to a body | `concept/11` §2 |
| Habitat | the inputs, limits, simulator and food of a problem | `concept/12` §1 |
| Habitat contract | what the owner's simulator must provide, and what Sporo provides in return | `concept/10` §6 |
| Maintainer | the person who decides what goes into this repo: approves an MVP's exit and settles a `Q-n`. Not the owner | `delivery/61` |
| Measure | a named number the judge computes from outputs; a `less` or `more` line scores one | `engine/23` R-SEA-06 |
| Niche | a kind of good answer (a play style, a district); the search keeps the best of each | `concept/11` §5 |
| Organ | one nature idea as a part of the life loop, plugged in at fixed points | `concept/11` |
| Owner | the developer who writes the setup file and the habitat's simulator, reads `why` and `diff`, and signs approvals; first of all a game designer who can code. Never someone who cannot code: they use an app built on Sporo | `SPEC.md` §0 |
| Plug point | one of the seven places an organ may change the engine | `engine/20` R-ARC-05 |
| Promotion log | MVP 0's list of every promotion test, kept in git; a promotion set is tested once | `mvp0/30` R-M0-17 |
| Promotion set | inputs used only to decide a fossil, never by the search | INV-2 |
| Promotion test | a paired statistical test (a bootstrap of the score, D-35) of a candidate against the baseline (and the live fossil) on the promotion set | `engine/23` R-SEA-09 |
| Season | one test round over a fixed set of saved inputs | `concept/10` R-CORE-04 |
| Season seed | `hash(project_seed, season_no)`, the root of every random choice in a season | `engine/24` R-DET-02 |
| Simulator | the owner's headless code that plays one saved case from its seed and returns the raw result; for a game, the rules and the bots | `concept/10` §6 |
| Senses | everything a candidate learns from the world; it can read nothing else | INV-5 |
| Setup file | what the owner writes: `habitat`, `seed`, `thrive`, optional organs, `fossil` | `concept/12` |
| Shadow | running a proposed fossil inside the engine on copies of real requests | `engine/23` R-SEA-11 |
| Train set | the inputs the search may use | INV-2 |

Game designers: the table from game-balance words (archetype, patch, win-rate target) to these words is `concept/13`
§1.

## 2. Plain twins

Learner mode accepts a plain word for each nature word (`concept/14` R-LRN-04).

| Nature word | Plain twin |
|---|---|
| `temperature` | `explore` |
| `pain` | `complaint` |
| `sleep` | `tidy` |
| `fossil` | `lock` |
| `metabolism` | `put away unused` |
