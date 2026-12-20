# 92 — Decisions, Open Questions and Risks

**Covers:** why each non-obvious design choice was made (`D-n`), what is still open (`Q-n`), recommendations for
MVP 1, what two design reviews found, and the risks Sporo carries.
**Read when:** you are about to change a decision, or you want the reasoning a rule does not carry.
**Owns:** `D-n`, `Q-n`. Rules live in their owning files. A new decision gets the next free number and the rules it
changes point back to it.

---

## 1. Decisions

D-1 to D-15 settle where the first idea and the reviewed design disagreed; the design wins.

**D-1 — The body is a typed WIT interface, not `plan(input, senses) -> output` over bytes.**
Bytes plus JSON let every candidate parse its own input and write its own output, so `1` and `1.0` compared unequal
and malformed output had to be guessed at. A WIT shape made from the habitat gives every language one typed interface;
an error result is a failed gate, and the engine writes canonical JSON itself. Bytes stay as a fallback.
→ `engine/22` R-IFC-01, R-IFC-02. MVP 0 keeps the plain Python function.

**D-2 — Shadow runs inside engine workers, never inside the owner's app.**
The first design ran the proposed fossil next to the live one inside the app, which meant unapproved code ran in the
app. Shadow now runs in the engine on sampled, redacted copies of real requests. → INV-4, `engine/23` R-SEA-11.

**D-3 — The owner's yes is a signed approval file.**
A "live" pointer in a database row could be edited by anyone with write access. An approval signs (bundle hash,
environment, sequence number, valid-until date); the runtime refuses a lower sequence number; a rollback is a new
approval. → `engine/22` R-IFC-08, `engine/25` R-SEC-05.

**D-4 — A separate promotion set replaces the "hidden test set".**
A hidden set used every season is slowly learned by selection. The promotion set is used only when a fossil is
proposed, in the judge's private runner, refreshed from new inputs, and never shown to the AI. → INV-2, `engine/23`
R-SEA-09, `engine/25` R-SEC-04.

**D-5 — Beating the baseline means normalized scores plus a paired test.**
`beat baseline <name>` had no statistics, and raw `thrive` lines in different units (minutes, orders) could not be
added fairly. Each line is divided by the baseline's value before weighting, and a fossil is proposed only if a paired
test shows it beats both the live fossil and the baseline. → `engine/23` R-SEA-06, R-SEA-09.

**D-6 — A simpler version from sleep is a normal new child.**
"Keep it if every answer is the same" checked only the saved inputs, so a rare case could break silently. A simpler
version goes through every gate, the promotion test, shadow and the owner's yes, and "same" compares canonical
outputs. → `concept/11` R-ORG-17.

**D-7 — The AI limit is a share of children plus a monthly money cap, and a season never waits for the AI.**
A fixed count (10 a season) was either too few to learn from or uncapped in money. → `engine/27`.

**D-8 — Builds run in a microVM; macros and build scripts only inside vetted libraries.**
A container shares the host kernel, and "no macros" was weaker than claimed for real crates. → `engine/25` R-SEC-01.

**D-9 — Rust bodies import nothing; Python bodies get one deny-all WASI-Virt layer.**
componentize-py output needs WASI. A virtual layer that denies everything and feeds random from the seed keeps Python
bodies deterministic. → `engine/24` R-DET-08.

**D-10 — The app calls fossils through the Sporo runtime, with fallback.**
How an app called a fossil was undefined. The runtime falls back to the previous fossil, then the baseline, and logs
it. → `engine/22` R-IFC-05.

**D-11 — Herd votes count once per person, only from enrolled devices.**
One driver with two phones could decide alone. → `concept/11` R-ORG-20.

**D-12 — The owner sees a pain's effect before confirming it; pains have quotas and end dates.**
Fake or careless complaints could rewrite behaviour. → `concept/11` R-ORG-15.

**D-13 — The first demo is card-game balance against hand-tuned numbers.**
Routing three drivers against OR-Tools was set up to lose. Card balance has no strong ordinary solver. Routing stays
as a stretch test. → P-7, `delivery/62`.

**D-14 — MVP 0 is a Python test with TOML; then the Rust engine; then the language.**
MVP 1 was too big, and Rust and WIT came before they were needed. A Python test answers whether the search can win
before the engine is paid for. → P-5, `mvp0/30`.

**D-15 — Organs plug in at seven named points.**
Four hook kinds did not fit all twelve organs. → INV-7, `engine/20` R-ARC-05.

**D-16 — Sporo is built first for game designers who can code.**
The first design spoke to everyone at once: a café, a shop, a server team, a game studio. A café owner cannot write a
simulator or a body template, so they were never a user of the framework. Game designers who code already run seeded
bot matches by hand, have no strong ordinary solver, and need many good answers at once (one per play style), which is
what `niches`, gates, the promotion test and replayable fossils give. The order after them: developers and researchers
who evolve code with an AI (MVP 2), performance and ops engineers (Later), teachers and learners (MVP 3). Small
businesses are served by apps built on Sporo. "The owner" always means a developer. → `SPEC.md` §0, P-8, `concept/10`
§6, `concept/13`, `delivery/62` R-RDM-05.

**D-17 — MVP 1 ships a ready body template for number tuning.**
For a balance problem the genes are numbers the game reads, so one template fits most of audience 1. With it, the owner
writes only the simulator, the measures and the setup file, which shrinks Q-5 for them. Where the simulator runs, in
which languages, and how the engine calls it were settled later by D-29. → `concept/10` §6, `engine/20` §2.

**D-18 — MVP 1's second test habitat is a game economy.**
It serves audience 1 and has a different shape from card balance: a season is simulated months and the targets are not
50% win rates, so it shows the engine is not built around one game. Data cleaning served no first-row audience and
needs `pain` and `immune`, which MVP 1 lacks. The cost is a believable player model. → `concept/13` §5, `delivery/62`.

**D-19 — The niche archive is in MVP 1; only the runtime hook waits for MVP 3.**
A best answer per play style is the main thing audience 1 gets, and MVP 1 must still run the MVP 0 setup file with its
`[niches]` table. The archive (policy plug point, R-ORG-11) is built in MVP 1; the hook that sends live calls to a
niche's fossil (R-ORG-12) waits for the runtime (moved to Later by D-27). → `SPEC.md` §4, `concept/11` §1.

**D-20 — The habitat determinism check and the audience order are binding.**
R-CORE-16 stays a rule: before the first season the engine runs a sample of cases twice and refuses a habitat whose
results differ, because an owner's simulator runs outside the sandbox (D-29). R-RDM-05 stays a
rule, not guidance under P-8: test habitats and worked examples follow the audience order of `SPEC.md` §0.

**D-21 — Simulator results live in their own table, keyed with the simulator's identity (PQ-A).**
A `results` row is keyed by `result_key` = hash(run output hash, case hash, simulator id, simulator settings hash).
`run_key` keeps the meaning R-STO-02 gives it. A changed simulator re-scores without re-running bodies, and the
simulator can never change silently, which hiding it inside the input set's hash would allow. → `engine/21` R-STO-07,
`docs/architecture` ARCH-4.

**D-22 — On the parameter road, genes are passed when the template is started (PQ-B).**
`body_hash` = hash(template hash, genome hash). One compiled template is cached and reused, so a child costs almost
nothing (R-ARC-02); writing genes into each WASM file would defeat the compile cache. The fossil names the template
and the genome; the code road (MVP 2) still makes its own WASM file.

**D-23 — Promotion tests are counted in a table, and promotion outputs sit in a vault only the judge reads (PQ-C).**
A `promotion_tests` row records every test run against a promotion set (candidate, set hash, test settings, verdict).
Q-10's "repeated runs" then has a count to limit, and a skipped row is a bug a test can catch. The vault is a named
area of the blob store that only the judge process can open (R-SEC-04). → `engine/21` R-STO-08.

**D-24 — A season replays only on the engine version that ran it (PQ-D).**
This keeps the promise small (P-4). Fossils still replay across versions through the old-fossil suite (R-IFC-09).
The promise can widen later, by an RFC, once the suite shows it holds. → `engine/24` R-DET-14.

**D-25 — The engine carries MVP 0's ideas, not its bytes (PQ-E).**
Python's generator and ChaCha20 give different numbers, and matching bytes would bind Q-17 to the engine for no user
gain. MVP 1 starts fresh with ChaCha20 streams and its own encodings. MVP 0 stays the reference test; its setup file
still runs on the engine, but its fossils are not replayed there. Q-17 is settled for Python alone.

**D-26 — `immune`'s quarantine cost is a built-in measure (PQ-F).**
A measure over outputs that carry a quarantine mark scores R-ORG-21's cost, so `immune` needs no policy plug point.
Later.

**D-27 — The niche routing hook moves to Later, with the runtime (PQ-H).**
MVP 3 has no live calls to route: the runtime library is Later (R-RDM-04). MVP 3 still keeps and proposes one fossil
per niche. R-ORG-12 is now tagged `Later`. This narrows D-19's "only the runtime hook waits for MVP 3".

**D-28 — The engine ships as separate role binaries in one download, behind one `sporo` command (PQ-G).**
Users get one download. The judge, proposer and signer stay separate binaries, so the walls of `engine/25` hold at
link time (ARCH-6).

**D-29 — From MVP 1 the simulator is the owner's own process, in any language, behind one small protocol (Q-18).**
Audience 1's game rules already exist in C#, GDScript, TypeScript, C++ or Python; making them compile to WASM puts the
biggest cost on the biggest barrier. The sandbox exists to contain untrusted candidate code, and the simulator is the
owner's own code that only ever sees a candidate's output (R-CORE-14). Determinism is checked, not enforced: the check
before the first season (R-CORE-16) plus a sample re-run in a fresh process every season, and results are stored
(D-21), so season replay reuses them. MVP 1 ships the protocol spec, a Python SDK and `sporo habitat check`; more SDKs
follow demand (C# for Unity likely first). A WASM simulator adapter, deterministic by construction, stays a later
option behind the same seam. Habitats where the candidate must act inside the simulation (an evolved bot) need
callbacks and are out of MVP 1. → `concept/10` R-CORE-18..21, `engine/25` R-SEC-09, `docs/architecture` S-3.

## 2. Open questions

| ID | Question | Blocks |
|---|---|---|
| **Q-1** | The card game itself: the spec gives 40 cards, attack 1–10, cost 1–8, play styles fast, slow and combo, and 10 000 bot matches per season, but no rules (turns, mana curve, how attack and cost interact, the bot policy per play style), no deck size or deck count per play style, no statement of what `plan` takes as input and returns, and no hand-tuned baseline numbers or who tunes them (§2.1). | MVP 0 step 1 |
| **Q-2** | What `decks_played` measures without real players, and how it stays a different measure from `distance_from_50pct_win_rate` (§2.1). | MVP 0 steps 3, 4 |
| **Q-3** | The exact math for `grow`, `field` and `trail`. | MVP 1 (`grow`), Later |
| **Q-4** | The full grammar of the setup language. | Level 1 of the language |
| **Q-5** | Each new kind of problem needs a body template written once, so "you do not write the program" is true only after a template exists. How small can a template be? | MVP 1 |
| **Q-6** | Prompt injection: planted text in real data can push the AI toward bad code. Redaction, made-up examples and the owner's yes reduce it but cannot remove it. | MVP 2 |
| **Q-7** | How to recover a lost owner key, and who may enroll devices for `herd`. | Later |
| **Q-8** | Data deletion rules per country; needs legal advice. | Later (real users) |
| **Q-9** | Whether componentize-py builds are reproducible. | Python candidates |
| **Q-10** | The promotion test: sign test or bootstrap, the confidence, the minimum gain, how many inputs or matches it needs, what one paired unit is, and how several niches and repeated runs are kept from inflating a pass (§2.1). | MVP 0 step 7 |
| **Q-11** | Whether the nature word or the plain word comes first in learner mode. | MVP 3 |
| **Q-12** | Real sizes for jobs and workers, until measured. | MVP 1 |
| **Q-13** | 20 programs over a few nights is a small search. Sporo may never beat OR-Tools on routing. | stretch test |
| **Q-14** | Web domains and a legal trademark check for the name. | first release |
| **Q-15** | What a niche holds in MVP 0. Play style tags a deck, but a candidate is one set of numbers for all cards, and a game ships one set. Either a niche scores candidates only on that style's matches (three card sets, and a rule to pick one), or niches are cells of a behaviour measure of the candidate (true MAP-Elites, one overall winner). This also decides what a pyribs archive "per niche" is: its measures, its cell count, and whether one fossil or one per niche is proposed. | MVP 0 steps 5, 7 |
| **Q-16** | The scoring formula. How `less` and `more` lines combine into one number (sign or inverse). What a line scores when the baseline's value is zero: `changes_from_current_cards` is always zero for the baseline, so dividing by it fails. How a `must` line written as a sentence (`"every cost between 1 and 8"`) is checked: a named check, like a measure, or a small expression. That `must` line can never fail, because the gene range already holds it. | MVP 0 steps 3, 4 |
| **Q-17** | The search's details, each of which changes the fossil. The first population (random in range, copies of the baseline, or mutated baselines). Whether some children come fresh from the seed (R-SEA-03). "Top 20%" of the archive or of the season's 20. "3% mutation" as a chance per gene or a share of genes, and the step size. How many seasons a run has, and where that number is written (the setup file has no key for it). The byte encoding of `hash(project_seed, season_no)` and of the stream derivation. The generator: Python's `random.Random` promises the same `random()` across versions but not the same `shuffle` or `randrange`, and R-QA-08 needs 3.12 and 3.13 to agree. | MVP 0 steps 5, 6 |
| **Q-18** | Settled by D-17 (the number-tuning template) and D-29 (the owner's process, any language, one protocol). | — |
| **Q-19** | Settled by D-18 (a game economy). | — |
| **Q-20** | Settled by D-19 (the archive in MVP 1). | — |

### 2.1 Options for the MVP 0 blockers

These are options, not decisions. Each is settled as a `D-n` before its slice (`docs/plan/mvp-plan.md` §1).

**Q-1, the baseline.** The test means nothing if the baseline is weak, and the person who builds the search also
tunes the baseline.

| Option | For | Against |
|---|---|---|
| Hand-tune the numbers before the search exists, with a stated time limit, then freeze the file | honest: the tuner cannot know what the search will find | the game is new, so nobody has real skill at it |
| Start from balanced numbers and break a few cards on purpose | the true answer is known, so a win is easy to check | it tests repair of a known fault, not "beat a human" |
| Take the rules and numbers of an existing open card game | a real human baseline | licence, and far more rules than a small simulator needs |

Also open under Q-1: the cost of the simulator. 10 000 matches for each of 20 candidates each season, in plain Python,
sets how many seasons a run can afford.

**Q-2, `decks_played`.**

| Option | For | Against |
|---|---|---|
| Count decks whose win rate is inside a band (45% to 55%) | simple | nearly the same as `distance_from_50pct_win_rate`, so one goal is counted twice |
| Model pick rates from win rates and score how evenly decks are picked | closer to "decks people play" | the pick model is made up; one more thing to tune |
| Count play styles that have at least one deck in the band | measures variety, which the distance line does not | coarse: only four values with three styles |
| Drop the line from the MVP 0 file | nothing invented | changes the setup file; the demo loses its `more` line |

**Q-10, the promotion test.**

| Option | For | Against |
|---|---|---|
| Paired sign test | few assumptions; no random choice, so nothing to seed | ignores the size of a gain, so the minimum gain needs a second rule; ties are dropped; weak on small sets |
| Paired bootstrap of the mean difference, pass if the lower bound is above the minimum gain | one rule covers confidence and gain | needs a seeded stream (R-M0-11) and a fixed resample count |

Points either choice must settle:

- **The paired unit.** Matches of one deck are not independent, and `changes_from_current_cards` is one number per
  candidate, not per input. The unit is likely a deck or a pairing, with the per-candidate line handled apart.
- **Several niches.** Testing the best of three niches gives three chances to pass by luck. Either correct the
  confidence for the number of tests, or propose one candidate per run.
- **Repeated runs.** The promotion set is fixed on disk. Running again with a new project seed until a fossil passes
  is the slow leak D-4 names. Options: fix the project seed and season count before the first run and record them;
  count every promotion test ever run against the set; or make a new promotion set per attempt.
- **The set size** follows from the minimum gain and the noise of a match, by a power estimate made before the set is
  generated.
- **A check of the test itself:** a candidate no better than the baseline passes no more often than the confidence
  allows, over many seeds (alongside AC-M0-11).
- **A "no" is a result.** MVP 0 asks whether the search can win. AC-M0-14 only describes a win; what is recorded and
  what happens next if the search loses is not written.

### 2.2 MVP 1 choices (kept for the reasoning)

These followed from D-16. The template part of Q-18 is settled by D-17, Q-19 by D-18, Q-20 by D-19, and where the
simulator runs by D-29.

**Q-18, the simulator.** Recommended: ship one body template for number tuning, so the owner of a balance problem
writes only the simulator, the measures and the setup file. Where the simulator runs needs a design review: it decides
what "replay" can promise for an owner's habitat (P-4). Settled by D-29.

**Q-19, the second habitat.**

| Option | For | Against |
|---|---|---|
| A game economy (`concept/13` §5), recommended | audience 1; a different shape from card balance (a season is simulated months, targets are not 50% win rates), so it shows the engine is not built around one game | needs a believable player model |
| A roguelike deckbuilder (`concept/13` §3) | audience 1; closest to what designers do by hand today | close to card balance, so it proves less |
| A fixed-body scheduler tuned by its numbers | a first step toward audience 2 without AI | serves audience 2 before audience 1 has a second habitat |
| Data cleaning (the earlier draft) | already sketched | no direct audience; needs `pain` and `immune` |

**Q-20, `niches` in MVP 1.** Recommended: the niche archive (the policy plug point, R-ORG-11) is in MVP 1, and only
the runtime hook that sends live calls to a niche's fossil (R-ORG-12) stays in MVP 3. Settled by D-19.

## 3. What the design reviews found

Two rounds of five critics each read the idea and then the architecture.

**Round 1, the idea.** All five said the twelve ideas did not yet share one core, and the program could change itself
with no one checking. The core rules (`concept/10`), the owner's yes and learner mode came from this round. Findings
by view: the language view found "candidate", "season" and fossil inputs undefined; the security view found that fake
complaints, fake orders or a stolen phone could rewrite live code; the working-developer view found that no one could
explain a route and that OR-Tools would win; the evolution view found score cheating, too little data and organs that
fight each other; the teaching view found overnight surprises, about 45 keywords and misleading metaphors.

**Round 2, the architecture.** About 40 problems. The two most serious: shadow ran unapproved code inside the owner's
app (D-2), and the hidden test set was used every season, so selection slowly learned it (D-4). Other findings led to
fenced finishing and write-once results (`engine/26`), pure saved organ state (R-ARC-06), mark-and-sweep cleanup
(R-STO-04), the decisions log (R-DET-04), memory min = max (R-DET-07), canonical JSON (R-DET-09), the paired test
(D-5), MVP 0 in Python (D-14), seven plug points (D-15), template manifests, a host-measured rule trace (R-ARC-04),
`sporo debug` and an owner inbox. Two suggestions were only partly taken: scaling stage 3 stays, marked Later, and the
custom language stays, but only after the engine works.

The honest result of both rounds: Sporo should win where there is no strong ordinary solver. Card-game balance and
data cleaning are the right first tests; routing is a stretch test Sporo may lose. Since D-16 the second test is under
review and settled as a game economy (D-18): data cleaning serves no first-row audience.

## 4. Risks

| Risk | Mitigation |
|---|---|
| **The simulator is not the game:** numbers balanced for bots may not be balanced for players, and a weak bot makes its play style look weak. | the baseline goes through the same simulator, so the comparison is fair even if the bots are not; the owner playtests before the yes; player complaints become `pain` tests (MVP 2); never fully solved. |
| **The simulator is the entry cost:** a designer with no headless game cannot start. | a short contract (`concept/10` §6), an example simulator in MVP 0, a ready template for number tuning (D-17), a simulator in any language with a Python SDK and `sporo habitat check` (D-29). |
| **Cheating the score:** evolved programs meet the words of the goal but not its meaning (specification gaming). | `must` gates, pain tests on all saved inputs, the promotion set, quarantine with a cost; never fully solved. |
| **Cost:** many programs over many seasons, and many AI calls. | hard CPU and money caps (`engine/27`), cheap parameter road, staged tests. |
| **Knowing why:** a grown program is hard to explain. | a family tree for every fossil, the host-recorded trace, `why` and behaviour-based `diff` (P-6). |
| **Changing itself while live:** a night rewrite could break a rare case. | no live self-change; every change through gates, promotion, shadow and a signed yes; rollback ready. |
| **Killing rare code:** metabolism could remove a yearly report or an emergency path. | `protect`, and put-away only with the owner's yes. |
| **Liars in the herd:** a hacked phone spreads fake rumors. | enrolled devices, signed rumors, one vote per person, one cap. |
| **Getting stuck:** a field settles in a fine but not best shape. | temperature and reheat. |
| **Privacy:** sleep replays real user inputs. | redaction, encryption at rest, end dates. |
| **Too many organs at once.** | a small core first (`seed`, `habitat`, `thrive`, `pain`, `fossil`), one organ per MVP step (P-2). |
| **CPU types:** the same answers on another CPU type are expected, not promised. | checked by replay (P-4). |
