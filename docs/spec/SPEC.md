# Sporo — Specification Index

**Sporo** is a framework where programs live. You do not write the program: you write the world it must live in, and
the engine grows, tests and keeps the best programs, season after season. Only a frozen, signed winner (a **fossil**)
that the owner approved ever works with real users.

Its first users are **game designers who can code** (§0). They have a headless simulator of their game and numbers to
balance: cards, units, an economy. Sporo searches those numbers, keeps a best answer for every play style, tests the
winner on inputs the search never saw, and gives back a result that replays byte for byte.

> **Sporo is an engine with a small setup language on top,** in the way Terraform is: the engine runs the seasons, the
> sandbox, the judge and the fossils, and the owner describes the problem in a short setup file (`concept/12`). It
> fits problems with no strong ordinary solver, and it must always beat a named baseline (P-3).

- **Implementation:** MVP 0 is a Python test (`mvp0/`, `mvp0/30`). From MVP 1 the engine is Rust with Wasmtime.
- **The owner writes three things:** the **seed** (genes), the **habitat** (inputs, limits, simulator) and the
  **pressure** (`thrive` lines and complaints). The simulator is the owner's own code (`concept/10` §6).
- **Open source:** Apache-2.0.

---

## 0. Who Sporo is for

This section is the lens for the rest of the tree: examples, defaults, error messages and test habitats are chosen
for the first row first (P-8, D-16). Lower rows stay in the design but are kept short.

| # | Audience | Their job | What they write | What Sporo gives them | First served | Barrier |
|---|---|---|---|---|---|---|
| 1 | **Game designers who can code** (indie and small studios): card games, roguelike deckbuilders, auto-battlers, game economies | balance numbers so every play style can win; today by hand, or with seeded bot runs started by hand | a headless simulator with bots, the measures, their current numbers as the baseline, a setup file | a search instead of hand tuning; a best answer kept per play style (`niches`); gates; a promotion test on held-out inputs; a fossil that replays byte for byte; `why` and `diff` | MVP 1 (MVP 0 proves the case on their problem, with a built-in game) | they must write the simulator (`concept/10` §6) |
| 2 | **Developers and researchers who evolve code with an AI** (a kernel, a scheduler, a heuristic) | find a better function than the hand-written one | a body template with a helper slot, a test set, the hand-written code as the baseline | exact replay that never calls the AI again; stored AI answers; the held-out promotion test; the approval gate; money caps | MVP 2 | a crowded field; they must write a template (Q-5) |
| 3 | **Performance and ops engineers** tuning settings (a server, a database) | find a faster mix of settings without breaking production | a test rig that replays saved traffic, the measures, default settings as the baseline | safety, not a better search: gates, shadow, a signed approval, rollback | Later (shadow and signing, R-RDM-04) | good tuners exist; timings on real hardware do not replay exactly (P-4) |
| 4 | **Teachers and learners** | see a search work, one step at a time | a small setup file on a ready habitat | learner mode: levels, no surprise changes, `sporo step` (`concept/14`) | MVP 3 | needs ready habitats; nothing to code |
| — | **Not a direct user: small-business owners** (a café, a shop) | better prices, routes, cleaner data | nothing: they cannot write a simulator or a template | an **app built on Sporo** serves them; that app's developer is the owner | — | — |

**The owner** is the person who writes the setup file and the habitat's code, reads `why` and `diff`, and says yes
to a fossil. The owner is a developer: they can code a headless simulator. The spec never assumes an owner who
cannot code. **The maintainer** is a different role: the person who decides what goes into this repo
(`reference/90`).

**What "served" means.** An audience is served by an MVP when a person outside this repo can bring their own habitat
and get a fossil. MVP 0 serves no one outside the repo: its game is built in.

---

## 1. How to use this spec

`SPEC.md` is the only file meant to be read every time. Everything else is loaded on demand. Each child file states
what it is for in its first five lines, so you can route without reading the body.

### Routing table

| If you are working on… | Read |
|---|---|
| Anything at all | this file (who Sporo is for, invariants, principles, scope, decisions index) |
| Candidates, genes, bodies, senses, seasons, the core rules, the life loop | `concept/10` |
| The habitat contract: what a simulator must provide, what the owner writes and what Sporo provides | `concept/10` §6 |
| One organ (`thrive`, `breed`, `niches`, `pain`, `sleep`, `trail`, …), what it does, when it is built | `concept/11` |
| The setup file: its five parts, the TOML form of MVP 0, levels, error messages | `concept/12` |
| Game-balance words in Sporo words; a worked setup file for a kind of problem (card balance, deckbuilder, auto-battler, game economy, then others) | `concept/13` |
| Learner mode: levels, plain twins, `sporo step` | `concept/14` |
| The engine's parts, body templates, the two roads of `grow`, plug points, tech choices | `engine/20` |
| *How* the engine is built: containers, crates and their dependency direction, flows, extension seams, format versions, fitness functions (design, not rules) | `docs/architecture/ARCHITECTURE.md` |
| The metadata tables, the blob store, keys, cleanup, end dates | `engine/21` |
| The body's WIT shape, the engine traits, the runtime API, the fossil file, the approval file | `engine/22` |
| One season, step by step: birth, grow, staged tests, scoring, organs, sleep, promotion, shadow, the owner's yes | `engine/23` |
| Seeds and streams, canonical bytes, the decisions log, sandbox settings, replay | `engine/24` |
| What is trusted, the walls (build sandbox, run sandbox, judge, approval chain), secrets, privacy | `engine/25` |
| One process to many machines, the job queue, fenced finishing | `engine/26` |
| AI budgets, caching, async AI children | `engine/27` |
| MVP 0: the Python test, its folder layout, setup file, steps and acceptance criteria | `mvp0/30` |
| MVP 1: the Rust engine, layout, reduced rules and acceptance criteria | `mvp1/31` |
| Tests, determinism checks, CI gates | `delivery/60` |
| Repo layout, branches, commits, progress from git, RFCs, license | `delivery/61` |
| The MVP order, what each MVP includes and excludes, exit criteria | `delivery/62` |
| Words and plain twins | `reference/90` |
| Prior work, the name, sources | `reference/91` |
| Why a design choice was made; open questions; risks | `reference/92` |

**Building MVP 0** needs only: this file, `mvp0/30`, `concept/12` §3, `engine/24`, `engine/23` R-SEA-06 and R-SEA-09,
`delivery/60` and `delivery/61`. The rest of the tree describes later MVPs.

**Building MVP 1** starts with `mvp1/31` and `docs/plan/mvp-plan.md` §2. Follow the slice's acceptance rows to
the rules they name. See `reference/92` D-56..D-61 for the engine decisions.

### Identifier scheme

| Prefix | Meaning | Defined in |
|---|---|---|
| `INV-n` | invariant | this file |
| `P-n` | design principle | this file |
| `D-n` | design decision | `reference/92` |
| `Q-n` | open question for the maintainer | `reference/92` |
| `R-<AREA>-nn` | binding rule | the owning child file |
| `AC-<AREA>-nn` | testable acceptance criterion | the owning child file |
| `CC-*` | code convention | `docs/code-conventions.md` |

Areas: `CORE` 10 · `ORG` 11 · `LANG` 12 · `LRN` 14 · `ARC` 20 · `STO` 21 · `IFC` 22 · `SEA` 23 · `DET` 24 · `SEC` 25 ·
`SCL` 26 · `AI` 27 · `M0` 30 · `M1` 31 · `QA` 60 · `REL` 61 · `RDM` 62.

### Status tags

Every rule carries the MVP that builds it: `MVP0` · `MVP1` · `MVP2` · `MVP3` · `Later` (do not build, do not
contradict). A rule tagged with a later MVP than the one in progress is design intent, not work. A rule tagged `MVP0`
that names a part built later is built in MVP 0 only in the form `mvp0/30` §5 gives. For MVP 1 see `mvp1/31` §5.
Each MVP gets its `AC-*` rows when it is planned (`delivery/62` R-RDM-03).

---

## 2. Invariants

These hold in every MVP. A change that breaks one is a design decision with an RFC, never a patch.

| ID | Invariant |
|---|---|
| **INV-1** | **Determinism is the product.** From the stored files and the decisions log, a season replays to the same winners, and the same project seed and inputs give the same fossil. Every random choice comes from a stream derived from the season seed. The only exceptions are MVP 0 input generation (D-49), shuffles from stored match seeds (R-M0-10) and the project-seeded promotion bootstrap (R-M0-16 promotion key). Nothing that affects a result reads a wall clock, a global generator, a salted hash or an unordered listing (`engine/24`). |
| **INV-2** | **The train/promotion wall.** The search, breed and every per-season score read only train inputs. Only the judge's promotion test reads the promotion set, and only pass or fail and totals leave it (`engine/23` R-SEA-09, `engine/25` R-SEC-04). |
| **INV-3** | **Gates first, score second.** A candidate that fails a gate is out. It is never ranked with a low score instead. Only survivors are ranked by the `thrive` lines (`concept/10` R-CORE-06). |
| **INV-4** | **Only an approved fossil acts.** No candidate reaches real users or the owner's app. A fossil goes live only on the owner's signed yes; shadow runs inside the engine (`engine/25`). |
| **INV-5** | **Senses are the only window.** A candidate learns about the world only through its input and its senses snapshot. It can read nothing else: no clock, network, files or organ state (`concept/10` R-CORE-03). |
| **INV-6** | **AI is untrusted and stored first** (from MVP 2). AI text is only ever source code for the build sandbox. Each answer is stored before use, so replay never calls the AI (`engine/27`). |
| **INV-7** | **Organs plug in at seven named points only.** An organ never calls a candidate, and a candidate never calls an organ (`engine/20` R-ARC-05). |
| **INV-8** | **Everything is named by its hash.** Genes, bodies, inputs, senses, runs and AI answers are canonical bytes named by their SHA-256. Finished work is found again by its name, never done again; stored rows are never edited except status fields (`engine/21`). |

## 3. Design principles

| ID | Principle |
|---|---|
| **P-1** | **Spec first.** This tree defines Sporo; the code never silently becomes the definition. |
| **P-2** | **Small core, one organ at a time.** No organ, language feature or engine part before its MVP (`delivery/62`). |
| **P-3** | **Always beat a named baseline.** Every habitat names the ordinary way it must beat; scores are divided by the baseline's value, and a fossil is proposed only if a paired test shows it wins. |
| **P-4** | **Small promises, kept.** Sporo promises only what it can check: replay on stored files, same output on the same CPU type and sandbox settings. Anything else is checked by replay, not promised (`engine/24`). |
| **P-5** | **Engine first, language later.** MVP 0 reads a TOML setup file and MVP 1 also reads the language; it grows only where people need it. |
| **P-6** | **Explainable winners.** Every fossil records its genes, seed and parents, so `why` and `diff` can say where it came from and what it changes. |
| **P-7** | **Honest about fit.** Sporo is for problems with no strong ordinary solver. A demo that an ordinary solver wins is a stretch test, never the first test. |
| **P-8** | **The first user is a game designer who codes.** Where two designs are otherwise equal, the one that makes a game designer's first fossil cheaper wins. Examples, defaults, error messages and test habitats serve the audiences in the order of §0. What only a lower row needs is built after what the first row needs (D-16). |

---

## 4. Scope

| Area | MVP 0 | MVP 1 | MVP 2 | MVP 3 | Later |
|---|---|---|---|---|---|
| Setup file | TOML | TOML and language Level 1 | — | Level 2 | full grammar |
| Body | Python `plan(input, senses)` | WASM component, typed WIT, fixed body templates | code gene (Rust only) | — | Python candidates |
| Organs | `thrive`, `breed`, `niches` (pyribs) | `seed`/`grow`, `thrive`, `population`, `breed`, the `niches` archive (D-19) | `pain` | `temperature`, `sleep` | the `niches` runtime hook (D-27), `energy`, `metabolism`, `trail`, `field`, `herd`, `immune` |
| Judge | gates, normalized scores, baseline, promotion test | gates, sandbox limits, scorecards, promotion test | promotion test in the private runner | — | — |
| Storage | TOML files in git | SQLite, blob folder, decisions log, replay | AI cache, budget | — | Postgres, S3-compatible |
| Fossil | TOML file | bundle | — | — | signing, runtime library, approvals, shadow (with a real user) |
| CLI | `run`, `why`, `diff` | `run`, `why`, `diff`, `debug` | inbox | `step` | `cost`, dashboard |

Not in any MVP: live self-change. Every live change waits for the owner's yes.

## 5. Components

| Component | Owner spec | Status |
|---|---|---|
| Parser and checker | `concept/12`, `engine/20` | MVP 1 (TOML reader in MVP 0) |
| Gene model, template kit, grow | `engine/20`, `engine/22` | MVP 1 |
| AI proposer | `engine/27` | MVP 2 |
| Sandbox runner | `engine/24`, `engine/25` | MVP 1 |
| Judge (gates, scores, promotion test) | `engine/23` | MVP 0 (Python), MVP 1 |
| Population store and niche archive | `engine/21`, `engine/23` | MVP 0 (pyribs), MVP 1 |
| Season scheduler | `engine/23`, `engine/26` | MVP 0 (loop), MVP 1 |
| Breeder | `concept/11`, `engine/23` | MVP 0 |
| Organs | `concept/11`, `engine/20` | per organ |
| Replay store and sleep | `engine/24`, `concept/11` | MVP 1 (replay), MVP 3 (sleep) |
| Owner inbox | `engine/20` | MVP 2 |
| Fossil registry | `engine/22` | MVP 0 (TOML), MVP 1 |
| Deploy and signer, runtime | `engine/22`, `engine/25` | Later (with a real user) |
| Command line tool | `engine/20` | MVP 0 (`sporo0`), MVP 1 |
| MVP 0 package `sporo0` | `mvp0/30` | MVP 0 |
| Rust workspace, SDK and habitats | `mvp1/31` | MVP 1 |

## 6. Architecture decisions (summary)

| Decision | Choice | Ref |
|---|---|---|
| Body shape | a typed WIT interface made from the habitat; an error result is a failed gate | D-1, `engine/22` |
| Shadow | inside engine workers on sampled, redacted copies of real requests | D-2, `engine/23` |
| Owner's yes | a signed approval file with a sequence number and a valid-until date | D-3, `engine/22` |
| Holdout | a promotion set used only when a fossil is proposed, in the judge's private runner | D-4, `engine/23` |
| Beating the baseline | scores divided by the baseline, plus a paired test against live and baseline | D-5, `engine/23` |
| Sleep | a simpler version is a normal new child, through every gate again | D-6, `concept/11` |
| AI limit | a share of children (default 30%) plus a monthly money cap; seasons never wait | D-7, `engine/27` |
| Builds | microVM builds; macros and build scripts only in vetted libraries | D-8, `engine/25` |
| Imports | Rust bodies import nothing; Python bodies get one deny-all WASI-Virt layer | D-9, `engine/24` |
| App API | the runtime, falling back to the previous fossil, then the baseline | D-10, `engine/22` |
| Herd votes | one vote per person, only from enrolled devices | D-11, `concept/11` |
| Pains | the owner sees a pain's effect first; quotas and end dates | D-12, `concept/11` |
| First demo | card-game balance against designer-tuned numbers; routing is a stretch test | D-13, `delivery/62` |
| First build | MVP 0 in Python with TOML, then the Rust engine, then the language | D-14, `delivery/62` |
| Organ hooks | seven plug points | D-15, `engine/20` |
| First user | game designers who can code; other audiences in the order of §0 | D-16, P-8 |
| Number tuning | MVP 1 ships a ready body template, so a balance problem needs a simulator and no template | D-17, `engine/20` §2 |
| Second habitat | MVP 1's second test habitat is a game economy | D-18, `delivery/62` |
| Measures | summarize all train results by unit, select units by tag and measure them with a separate MeasureId | D-56, `mvp1/31` |
| MVP 1 rules | the engine's acceptance criteria and reduced rules live together | D-57, `mvp1/31` |
| Engine streams | tagged SHA-256 keys, ChaCha20, separate project keys for the first check and the bootstrap | D-58, `engine/24` |
| Workers | a thread pool and a spawned judge runner, with no compiled machine code read from disk | D-59, `engine/25` |
| Promotion history | import spent sets from MVP 0 and close tested runs to more seasons | D-60, `mvp1/31` |
| Simulator timeouts | retry at most three times, then stop the run and name the case | D-61, `mvp1/31` |
| Niches in MVP 1 | the niche archive is built in MVP 1; the runtime hook waits for the runtime | D-19, D-27, `concept/11` |
| Binding checks | the habitat determinism check (R-CORE-16) and the audience order (R-RDM-05) are rules, not guidance | D-20 |
| The simulator | the owner's own process in any language, one protocol over stdin/stdout, checked every season | D-29, `concept/10` R-CORE-18..21 |
| MVP 0 game | Legends of Code and Magic 1.2 with its own small battle engine; the baseline is the published card values; genes are the cost, attack and defense of the 116 creatures | D-30, `mvp0/30` |
| MVP 0 measures and score | `decks_played` is an effective number of decks; the score is a weighted mean of gains over the baseline; a zero baseline needs a `scale`; a `must` is a named check | D-31, D-32, `engine/23` |
| MVP 0 niches | a play style's own archive and objective over whole card sets; one fossil proposed for a run | D-33, `mvp0/30` |
| MVP 0 search and seeds | fixed operators, SHA-256 seed encodings and an own counter generator; `[run] seasons` | D-34, `mvp0/30` R-M0-16 |
| Promotion test | a paired bootstrap of the whole score over promotion decks, 95% confidence, minimum gain 0.05; one test for each promotion set; a "no" is recorded | D-35, `engine/23` |
| MVP 0 run size | matches in parallel workers with byte-identical results; one to two hours on 8 cores | D-36, `mvp0/30` R-M0-13 |
| Later questions | `grow` math, the grammar, template size, real sizes, prompt injection, key recovery, deletion, Python builds, learner words, routing and the name each have a recorded default | D-37..D-47, `reference/92` |
| Engine | Rust with Wasmtime; SHA-256, ChaCha20, minisign, SQLite then Postgres | `engine/20` §5 |
| License | Apache-2.0 | `delivery/61` |

## 7. Source of truth

| Artifact | Owner |
|---|---|
| What Sporo does | this spec tree |
| What to build next and how it splits | `docs/plan/mvp-plan.md` |
| Progress | git: the `mvpN-<name>` branch, its slice commits, the `mvpN-verified` tag (`delivery/61` R-REL-04) |
| How code is written | `docs/code-conventions.md` |
| A fossil's behaviour | its stored body and seed, replayed (`engine/24`) |

---

## 8. File tree

```
docs/spec/
  SPEC.md                         this file
  concept/
    10-core-model.md              the big idea, candidates, senses, seasons, the core rules, the life loop,
                                  the habitat contract
    11-organs.md                  the twelve organs, their setup lines, plug points and MVPs
    12-setup-language.md          the setup file's five parts, organ picking, the TOML form, levels
    13-examples.md                game words in Sporo words, game setup files first, then other fields
    14-learner-mode.md            levels, no surprise changes, plain twins, short errors
  engine/
    20-architecture.md            layers, components, body templates, plug points, tech choices
    21-data-storage.md            metadata tables, blob store, hash keys, cleanup, end dates
    22-interfaces.md              WIT body, engine traits, runtime API, fossil and approval files
    23-season.md                  one season end to end, scoring, promotion test, shadow, the owner's yes
    24-determinism-replay.md      seeds and streams, canonical bytes, decisions log, sandbox settings
    25-security.md                trust table, the walls, secrets, privacy
    26-scaling.md                 one process to many machines, job safety
    27-ai-cost.md                 budgets, cache, async AI children
  mvp0/
    30-python-test.md             MVP 0: layout, setup file, steps, MVP 0 forms, acceptance criteria
  mvp1/
    31-rust-engine.md             MVP 1: layout, engine rules, MVP 1 forms, acceptance criteria
  delivery/
    60-testing.md                 test rules, determinism checks, CI gates
    61-repo-release-governance.md repo layout, branches, commits, progress from git, RFCs, license
    62-roadmap.md                 MVP order, scope per MVP, exit criteria
  reference/
    90-glossary.md                words and plain twins
    91-background.md              prior work, the name, sources
    92-decisions-questions.md     index of decisions D-n, open questions Q-n, review findings, risks
    92a-decisions-001-055.md      D-1 to D-55
    92b-decisions-056-079.md      D-56 to D-79
    92c-decisions-080-on.md       D-80 on

docs/architecture/                how Sporo is built; design, not rules (it cites this tree and owns no ids)
  ARCHITECTURE.md                 index, goals, containers, trust boundaries; routes to its five child files
```
