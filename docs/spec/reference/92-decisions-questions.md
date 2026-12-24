# 92 — Decisions, Open Questions and Risks

**Covers:** why each non-obvious design choice was made (`D-n`), the questions that were open and the decision that
settled each (`Q-n`), what two design reviews found, and the risks Sporo carries.
**Read when:** you are about to change a decision, or you want the reasoning a rule does not carry.
**Owns:** `D-n`, `Q-n`. Rules live in their owning files. A new decision gets the next free number and the rules it
changes point back to it.

---

## 1. Decisions

D-1 to D-15 settle where the first idea and the reviewed design disagreed; the design wins. D-30 to D-36 settle the
questions that blocked MVP 0. D-37 to D-47 settle the rest. D-48 fixes the MVP 0 battle rules and draw order.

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
It serves audience 1 and has a different shape from card balance: a season is simulated months (days since D-88) and
the targets are not 50% win rates, so it shows the engine is not built around one game. Data cleaning served no
first-row audience and needs `pain` and `immune`, which MVP 1 lacks. The cost is a believable player model. →
`concept/13` §5, `delivery/62`.

**D-19 — The niche archive is in MVP 1; only the runtime hook waits for MVP 3.**
A best answer per play style is the main thing audience 1 gets, and MVP 1 must still run the MVP 0 setup file with its
`[niches]` table. The archive (policy plug point, R-ORG-11) is built in MVP 1; the hook that sends live calls to a
niche's fossil (R-ORG-12) waits for the runtime (moved to Later by D-27). → `SPEC.md` §4, `concept/11` §1.

**D-20 — The habitat determinism check and the audience order are binding.**
R-CORE-16 stays a rule: before the first season the engine runs a sample of cases twice and refuses a habitat whose
results differ, because an owner's simulator runs outside the sandbox (D-29). R-RDM-05 stays a
rule, not guidance under P-8: test habitats and worked examples follow the audience order of `SPEC.md` §0.

**D-21 — Simulator results live in their own table, keyed with the simulator's identity (PQ-A).**
Each case in a stored batch (D-77) is identified by `result_key` = hash(run output hash, case hash, simulator id,
simulator settings hash).
`run_key` keeps the meaning R-STO-02 gives it. A changed simulator re-scores without re-running bodies, and the
simulator can never change silently, which hiding it inside the input set's hash would allow. → `engine/21` R-STO-07,
`docs/architecture` ARCH-4.

**D-22 — On the parameter road, genes are passed when the template is started (PQ-B).**
`body_hash` = `sporo/body/v1` over (template hash, baseline value hash, genome hash).
The template hash is `sporo/template/v1` over the SHA-256 of the manifest's RFC 8785 bytes and the SHA-256 of
the `.wasm`, binding choice lists, table names and ranges. The baseline value hash is the SHA-256 of the RFC 8785
bytes of the parsed baseline document, never its raw bytes.
Before hashing the baseline document and template manifest, encode integers of magnitude 2^53 or more as strings (R-M1-01).
Applying template output to the baseline on the host
belongs to derivation v1. No key built on `body_hash` carries the plan hash.
One compiled template is cached and reused, so a child costs almost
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

**D-30 — The MVP 0 game is Legends of Code and Magic 1.2, and the baseline is its published card values (Q-1).**
A game invented for the test has no human baseline: the person who builds the search would also tune the numbers.
Legends of Code and Magic (LOCM) 1.2 is a small two-player card game made for AI research. Its 160 cards (116
creatures, 24 green items, 12 red items, 8 blue items) were tuned by its designers, and those published values are the
baseline. Nobody in this project tunes them. What follows from it:

- **The card list is vendored** from an MIT-licensed copy (the authors' repository
  `acatai/Strategy-Card-Game-AI-Competition`, or `gym-locm`), with the MIT copyright notice and a citation of the LOCM
  paper. It is never copied from `CodinGame/LegendsOfCodeAndMagic`, which has no license. → `mvp0/30` R-M0-14.
- **Genes:** the cost, attack and defense of the 116 creatures, 348 genes. Ranges are those the published creatures
  span: cost 0 to 12, attack 0 to 12, defense 1 to 12. Items keep their published values: an item's attack and defense
  are signed changes (a red item's are negative), so one range cannot hold a creature's numbers and an item's.
- **`sporo0` has its own small LOCM 1.2 battle engine** and does not use `gym-locm` at run time. `gym-locm` reads the
  global `random` in some bots, reseeds without a seed when a state is cloned, ships a wheel without the card list, and
  takes fixed decks only through private attributes. A parity test against `gym-locm`, for developers only, checks the
  engine. → R-M0-15.
- **Bots:** deterministic ports of `gym-locm`'s rule-based and max-attack battle agents. Both keep the reference
  agent's order for equal choices (D-48). Neither uses randomness or search. There is no draft phase. A deck is a
  fixed list of 30 card ids.
- **Play styles**, set by a deck's cards (by published values, never a candidate's) and the bot that plays it: `fast`
  (cheap creatures, the max-attack bot), `slow` (costly cards, Guard creatures and red or blue items, the rule-based
  bot) and `combo` (green items on creatures with Lethal, Ward or Drain, the rule-based bot). → R-M0-03.
- **`plan(input, senses)`** runs once for a candidate. Its input is the card list; its output is the card list with the
  genes applied. A match is `simulate(tuned, pairing, match_seed) -> {winner, turns}` (`concept/10` R-CORE-14).

The first plan, an invented 40-card game with a time-boxed hand-tuning step, is dropped. → `mvp0/30` R-M0-03,
R-M0-14, R-M0-15, `concept/12` §3.

**D-31 — `decks_played` is the effective number of decks under a fixed pick model (Q-2).**
A deck's pick weight is `w = max(0, win_rate - 0.40)^2`, and `decks_played = (sum of w)^2 / (sum of w^2)` over all decks
of the set (the inverse Simpson index). It runs from 1 to the number of decks and is never zero. One dominant deck
lowers it sharply and a weak deck hardly counts, while `distance_from_50pct_win_rate` is linear and the same on both
sides, so one goal is not counted twice. It uses only `+ - * /`, so no `exp` or `log` can differ between machines
(R-QA-08). The cost is a made-up pick model with two fixed numbers. → `mvp0/30` R-M0-05.

**D-32 — The score is a weighted mean of gains over the baseline; a zero baseline needs a `scale`; a `must` is a named
check (Q-16).**
For each `thrive` line, `n = value / baseline value`, so the baseline is exactly 1.0. The gain is `1 - n` for a `less`
line and `n - 1` for a `more` line, and `score = sum(weight * gain) / sum(weight)`. The baseline scores 0 and higher is
better. The sign form keeps a `less` line bounded; an inverse (`baseline / value`) grows without limit as the value
nears zero. When the baseline's value is zero, the line must carry a `scale`, and `n = 1 + value / scale`; a zero
baseline without a `scale` is refused. `changes_from_current_cards` is such a line. A `must` line is a named check with
parameters, registered like a measure; free text is refused (R-LANG-04). The line `"every cost between 1 and 8"` could
never fail, because the gene range already holds it, so the MVP 0 file gates on `cards_changed_at_most` instead. The
baseline must pass every gate. → `engine/23` R-SEA-06, `concept/11` R-ORG-02, `concept/12` §3, `mvp0/30` R-M0-05.

**D-33 — A niche is a play style's own archive and objective over whole card sets, and a run proposes one fossil
(Q-15).**
A candidate is always one full set of card numbers, scored once on every train match, because a game ships one set.
Niche `s` ranks candidates by the score of D-32 with the distance line taken over the decks tagged `s`; the other lines
cover the whole set, so a candidate that helps one style by breaking another still pays. Each niche has one pyribs
`GridArchive` with one measure, the number of cards changed, in 10 cells, so a niche keeps its best answer for each
size of patch. pyribs only stores: its emitters and its sampling are never used. A child enters only its own niche's
archive, which keeps niches independent across seasons (AC-M0-09). A run proposes the one elite with the best overall
score, so one promotion test is run, not three. The other choice, one archive of behaviour cells, would end "one archive
per niche". → `mvp0/30` R-M0-06, R-M0-07.

**D-34 — The search's details, the seed encodings and the generator are fixed (Q-17).**
The generator is `sporo0`'s own: SHA-256 in counter mode, with integers by rejection. Python's `random.Random` promises
the same `random()` across versions but not the same `shuffle` or `randrange`, and R-QA-08 needs 3.12 and 3.13 to
agree. Every seed and stream key is SHA-256 over a tag and fixed-width fields. The first population is the baseline
and mutated baselines: a random start would change every card and fail the gate of D-32. Each later season two
children per niche are fresh mutated baselines (R-SEA-03). Parents are the top 20% of the niche's archive at the start
of the season. A child takes each card whole from one parent. Mutation is a chance per gene, one step up or down.
`population` is children per niche per season, and the season count is a new key, `[run] seasons`. By D-25 none of this
binds the engine. → `mvp0/30` R-M0-06, R-M0-16, `engine/24` R-DET-02.

**D-35 — The promotion test is a paired bootstrap over promotion decks of the whole score, once per promotion set
(Q-10).**
The paired unit is a promotion deck: the baseline and the candidate play the same seeded matches, so each deck has two
win rates. Decks are resampled within each play style 10 000 times; each resample recomputes every `thrive` line for
both sides and the score of D-32. The candidate passes if the 5th percentile of the score is above the minimum gain,
0.05. One rule covers the confidence (95%, one-sided), the gain and the per-candidate line, which a sign test cannot.
The set has 60 decks (changed by D-87), from a power estimate: with a per-deck spread of about 0.46 in score, a true
gain of 0.20 is found four times in five. A run proposes one candidate (D-33), so several niches cannot inflate a pass.
A promotion set is tested once: every test is a row in a log kept in git, and a new attempt needs a newly generated set
(D-4, D-23). A test of the test checks that candidates no better than the baseline pass no more often than the
confidence allows. A "no" is a result: it is logged, no fossil is written, and after three attempts that changed only
`seasons` or `population` the answer "the search did not beat the published values" is recorded as a decision, and MVP 1
then needs an RFC. Decks share matches, so they are not fully independent; the test of the test is the guard.
→ `mvp0/30` R-M0-07, R-M0-11, R-M0-17, `engine/23` R-SEA-09.

**D-36 — Matches run in parallel worker processes, and the run is sized for one to two hours on 8 cores.**
A LOCM match takes about 1 to 2 ms in Python. Each match has its own seed and no state (R-M0-10), so matches are spread
over worker processes and joined in input order; the worker count never changes a byte of any result. The train set is
30 decks (10 per play style), every pair played 8 times, 3 480 matches for each candidate (changed by D-87). With 20
children for each of 3 niches and 100 seasons, a run is at most 6 000 candidates, about 21 million matches: 6 to 12
CPU-hours, so about one to two hours on 8 cores. The promotion set (60 decks, every pair played 6 times, 10 620 matches)
is played only by the baseline and the one proposed candidate, so its size costs almost nothing and D-35's power
estimate stands.
→ `mvp0/30` R-M0-04, R-M0-13.

**D-37 — `grow` is a deterministic, depth-capped expansion; its math waits for a template that needs it (Q-3).**
A grow rule `part -> [smaller parts]` picks by gene value, stops at a depth cap, and the expanded tree, written as
canonical bytes, is part of the genome hash. The number-tuning template (D-17) has no grow rules, so the exact math is
written with the first template that has them. The math of `field` and `trail` is written when those organs are built
(Later). → `engine/20` §2.

**D-38 — No grammar is written before the engine works (Q-4).**
The syntax of language Level 1 is a one-to-one surface of the TOML keys in use after MVP 1's two habitats, and it compiles to
the same plan (R-LANG-07). → `concept/12` §5.

**D-39 — A body template aims at a manifest and under 50 lines of code (Q-5).**
`sporo template test` checks a template. The number-tuning template covers the first audience (D-17), so they write
none; a second template waits for MVP 2. → `engine/20` §2.

**D-40 — Real job and worker sizes are measured as an MVP 1 exit item (Q-12).**
The estimate of `engine/26` §3 stays a hypothesis until then. MVP 1 measures a sandbox start, a simulator batch
round trip and cases per second, and its defaults come from those numbers. One job stays one child (R-SCL-04).

**D-41 — Prompt injection is a risk Sporo carries, not a blocker (Q-6).**
The AI sees only made-up or redacted examples and never the promotion set, its answer is only source code for the build
sandbox (INV-6), and every fossil waits for the owner's yes. → `engine/25`, §4.

**D-42 — A lost owner key is not recovered; only the owner's key enrolls devices (Q-7).**
A new key is a new root of trust, brought in by the offline recovery key. Fossils approved under the old key stay valid
until their valid-until date. → `engine/25` (Later).

**D-43 — Every saved real input has an end date and can be deleted by its hash; fossils hold no personal data (Q-8).**
This is the default stance. Before the first real user, a lawyer checks deletion rules per country, and how a deletion
request meets rows that are never edited (INV-8). → `engine/25` (Later).

**D-44 — componentize-py builds are treated as not reproducible until a test shows otherwise (Q-9).**
The test: build the same source twice in two clean microVMs and compare the hashes. Replay never rebuilds (R-DET-12),
so the answer only limits the audit job. → `engine/24` (Python candidates, Later).

**D-45 — Learner mode shows the plain word first; the reference docs show the nature word first (Q-11).**
The parser accepts both (R-LRN-04). → `concept/14`.

**D-46 — Routing stays a stretch test with a stated compute budget, and a loss is published (Q-13).**
A small search may never beat OR-Tools on routing (P-7). Nothing is built for it before the stretch test is planned.

**D-47 — The name is checked before the first release (Q-14).**
The check covers web domains, the package registries (crates.io, PyPI, npm), the GitHub name and a trademark search by
a lawyer. The crate and PyPI names are reserved early. → `reference/91`.

**D-48 — MVP 0 battle reference and draw order.**
MVP 0 follows LOCM 1.2, using `gym-locm==2.0.0b1` as its executable battle reference. Simultaneous lethal damage
awards the second player the win. Turns count one-based battle rounds. The two battle bots preserve the reference
agents' ordered choices, including stable attack ties, hand order and left-to-right lane order. Neither bot draws
random numbers. A match makes one stream from its match key, shuffles copies of deck A then deck B in stored pairing
order without resetting or aligning the stream, and draws from index zero. The first-player field assigns seats
independently of shuffling. Parity bypasses shuffling in both engines. → `mvp0/30` R-M0-03, R-M0-10, R-M0-15, R-M0-16,
AC-M0-18, AC-M0-21.

**D-49 — MVP 0 input generation and identity.**

1. Train uses seed 1. Promotion starts at 2 and advances by one per fresh attempt (R-M0-17). These unsigned 64-bit
   generation parameters are independent of the project and season seeds and add no setup keys (R-LANG-04).
2. Use one R-M0-16 stream per set keyed by SHA-256 of `"sporo0/inputs/v1\0" || name(set) || u64be(set_seed)`.
   The set is exactly `train` or `promotion`. Start at block zero and retain unused words across all draws,
   rejections and phases in serial order.
3. Generate `combo`, `fast`, then `slow`, accepting 10 decks per style for train and 20 for promotion. Assign
   consecutive integer ids from zero in acceptance order across styles.
4. Rebuild each pool per attempt from the vendored published list, two adjacent copies per eligible card id in
   ascending numeric order. Draw with `pool.pop(stream.below(len(pool)))`, keeping the remaining order.
5. Draw 10 `itemGreen` then 20 creatures from separate pools for combo, 30 creatures for fast and 30 cards from
   the full pool for slow. Finish the attempt before applying R-M0-03. Count each combo creature copy bearing
   L, W or D once. A slow card can meet several minima at once.
6. Store ids sorted numerically with multiplicities. This tuple alone identifies a deck. Reject duplicates within
   the set and for promotion against train. Any rejection consumes all draws and retries the same slot.
7. After all N decks, loop in ascending order over i from 0 to N−2, j from i+1 to N−1, then r from 0 to k−1
   (k = 8 train, 6 promotion). Store `deck_a = i`, `deck_b = j`, `first = r mod 2` (0 means A). Seats take no
   draws. Draw `match_seed = stream.u64()` until unused in this set and for promotion absent from train.
   R-M0-16 and D-48 govern shuffling.
8. Generate offline. Promotion regenerates train in memory for exclusions. Train never consults promotion.
   Search imports only the train loader and shared pure definitions. Only the promotion test uses the promotion
   loader. Search and its baseline cache have no dependency on promotion data.
9. Write `data/<set>/decks.toml` and `data/<set>/pairings.toml`. Both start with `version = 1`, `set = "<set>"`,
   `set_seed = "<decimal>"` in order. In generation order write `[[decks]]` with `id`, `style`, `cards` or
   `[[pairings]]` with `deck_a`, `deck_b`, `first`, `match_seed` in that order.
10. Use UTF-8 without BOM, LF only, one assignment per line with one space each side of `=`, one blank line
    before each record and none elsewhere, exactly one final LF. Arrays use one line, `, ` separators and no
    inner padding. Double-quote strings. Both seeds are unsigned decimal strings. Other numbers are decimal
    integers. Never pad numbers with leading zeros. Allow no comments or extra keys.
11. For exact deck and pairing file bytes D and P, record lowercase hexadecimal
    `SHA256(u64be(len(D)) || D || u64be(len(P)) || P)`. Reject noncanonical bytes, inconsistent headers,
    invalid styles, duplicate decks or seeds and any schedule deviation. Preserve inputs named by every fossil
    and promotion log row.
12. Consume decks by numeric id. Match index is zero-based record position and pair index is `match_index // k`.
    Workers return results in match-index order. Require `habitat.matches_per_season` to equal the train match
    count on disk. Bootstrap with the separate R-M0-16 promotion key within each style in ascending deck-id order.

→ `mvp0/30` R-M0-03..05, R-M0-07, R-M0-10..13, R-M0-16..17, `engine/24` R-DET-01..03, AC-M0-04, AC-M0-05,
AC-M0-15, AC-M0-16, AC-M0-17, AC-M0-20, AC-M0-22.

**D-50 — MVP 0 baseline identity, storage and scoring order.**

1. Score the baseline once per input set, card list, baseline genes and simulator and scoring versions. Use separate
   untracked caches at `mvp0/data/<set>/baseline/<key>.toml`. Train uses the train path guard. Only the promotion
   test loads the promotion set or touches its cache (INV-2).
2. The key is lowercase hexadecimal SHA-256 of the ordered TOML identity fields: format version, simulator version,
   scoring version, set name, `Inputs.set_hash`, SHA-256 of the published card records and the genome hash. Save
   the identities, integer wins and matches in ascending deck id order, the three whole-set measures and, for
   train only, distances in `combo`, `fast`, `slow` order. Use UTF-8, LF, fixed field order, one final LF and quoted
   `float.hex()` for floats. Check the payload checksum, identity, schedule and measures on reload. Refuse an invalid
   cache. Recompute normalized lines and scores from the current setup.
3. Check gates before play, counting a creature once however many genes changed (INV-3). Use each pairing's stored
   first seat and seed. Credit the winning deck id and retain zero-win decks. A style uses its decks' whole-schedule
   records and its own baseline distance. If only one of the style and whole-set baseline distances is zero, refuse
   the distance line and name the style. Require `scale` exactly on lines with a zero baseline.
4. Require nonempty domains, positive matches per deck and positive integer line weights. Accumulate floats from
   `0.0` in id order, then score `less` lines before `more`, each in file order. For `decks_played`, take
   `x = max(0.0, wins / matches - 0.40)`, `w = x * x`, accumulate `w` and `w * w` and return
   `(sum_w * sum_w) / sum_w2`. Refuse zero total pick weight.

→ `mvp0/30` R-M0-05, R-M0-06, R-M0-10, AC-M0-06, AC-M0-07.

**D-51 — MVP 0 search draw order, archive updates and winning ancestry.**

A season freezes every niche's eligible parents before birth. Niches follow the input styles in name order, then
children in ascending number. Each purpose uses one continuous stream per season, niche and child. The baseline consumes
no draws. Mutated baseline copies use `fresh` for their entire mutation. Bred children use `parents`, `mix` and `mutate`
separately.

For `k` eligible parents, one parent supplies both places when `k = 1`, without a draw. Otherwise draw `a = below(k)`.
When `k = 2`, take `b = 1 - a`. For larger pools draw `b = below(k - 1)` and increment it when `b >= a`. In creature id
order, `below(2)` selects parent zero or one for the whole triple. For mutation, visit cost, attack and defense in
creature id order. Each successful `below(100) < mutate_pct` immediately consumes `below(2)`, zero for down and one for
up. Reflect an outward step without a draw. With no change, draw `below(348)` and then the direction. A gene range must
permit a step.

A rejected birth consumes its slot. One run shares train results by genome hash across every niche and season. Each
birth is offered only to its own niche. Count changed creatures for the archive and gate, and absolute gene differences
for the score. Resolve cell winners before refilling the same pyribs archive in cell order. Its unused generator
receives the season-zero seed at construction and supplies no search draws.

An identical incumbent keeps its birth record. Repeated winning genes retain the earliest birth by season, niche order
and child number. A baseline has no parents, a fresh mutation names the baseline, and a bred child names both parents in
draw order. The canonical search archive records the retained genes, scores and births and identifies the one final
proposal.

→ `mvp0/30` R-M0-05, R-M0-06, R-M0-08, R-M0-12, R-M0-13, R-M0-16, AC-M0-08..10, AC-M0-16, AC-M0-17, `engine/24`
R-DET-02..03.

**D-52 — MVP 0 promotion replay identity.**

A promotion log row includes the search `run_id` in addition to R-M0-17's fields. It binds effective seasons and
population, input identities and search, simulator and scoring versions. Before promotion simulation, compare the known
identity, proposal and settings against any existing row for that set. Refuse a mismatch naming the set. An identical
rerun recomputes the result and requires byte-identical row contents without appending. Preserve rows in attempt order.
Verify the promotion files against the generator for their declared seed so a header edit cannot grant a fresh attempt.
Name the set by its D-49 hash even when parsing or train exclusion checks fail. Encode finite floating-point values
as quoted `float.hex()` strings. A nonfinite whole-set score or any nonfinite draw consumes the attempt with verdict
`undefined` before sorting. Validate new rows with the same checks used on replay.

→ R-M0-07, R-M0-11, R-M0-13, R-M0-17, AC-M0-22, D-50, D-51.

**D-53 — MVP 0 fossil identity, canonical layout, immutable publication and replay.** Approved 2026-12-21.

Use `sporo0-` plus SHA-256 of `"sporo0/fossil/v1\0"` followed by raw run, promotion and genome digests. Format 1 orders
`fossil` (format, id, run_id, genome_hash, baseline_genome_hash), `run` (project_seed, seasons, population, then format,
search, simulator and scoring versions), `birth` (season, season_seed, niche, child, kind, parents), `inputs` (setup,
baseline, cards, train and promotion hashes), `versions` (sporo0, ribs, numpy, tomli_w), `genes` (values, parent_values),
`train.winner`, `train.baseline`, then `promotion` (resamples, index, minimum_gain, lower, whole, verdict). Each train
table holds distance_from_50pct_win_rate, changes_from_current_cards, decks_played, wins and matches in deck id order,
then overall, combo, fast and slow with score and normalized lines in D-50 order. Niche tables start with distance.

Use default tomli-w 1.2.0 bytes, UTF-8, one final LF, quoted finite `float.hex()`, quoted unpadded decimal u64 project
seed and 64 lowercase hex digits for season seed and digests. Keep effective D-52 counts and D-51 birth snapshots
of all 348 genes per direct parent in draw order, including repeats. Assemble in the main process with zero extra
draws. Publish atomically after a logged pass. Accept identical bytes and refuse conflicts naming the fossil.
Check format first (RFC 0001), exact canonical bytes, types, ranges, ancestry and parent hashes, derived identities
and a pass under fixed settings. Replay checks inputs, gates and train records and scores, then reproduces promotion
against the matching passing log row. Refuse any mismatch. Replay never appends or publishes.

→ R-M0-08, R-M0-09, R-M0-11..13, R-M0-16..17, R-DET-01..03, R-DET-09, D-49..52, AC-M0-12..14, AC-M0-17, AC-M0-22.

**D-54 — MVP 0 finite weight denominator.** Approved 2026-12-21.

During setup validation, start at `0.0` and use `+= float(weight)` for each positive integer weight in D-50 order
(`less` then `more`, each in file order). Refuse a conversion overflow or a nonfinite running total before simulation.
Name the first offending key, including the direction and line index, for example `thrive.more[0].weight`.
Apply the same check in `score()` for callers that construct the records directly. Keep the arithmetic for accepted
setups unchanged.

→ R-M0-02, R-M0-05, AC-M0-03, AC-M0-06, D-50.

**D-55 — MVP 0 body arguments and planning gate.** Approved 2026-12-21.

`plan(input, genes)` takes the published card list and the candidate's triples in creature id order. It uses no
senses snapshot and makes no draws. The body raises `PlanError` when it cannot plan a candidate. Other exceptions
propagate. A baseline planning failure refuses the run even when the match records are cached.

Search treats `PlanError` like a failed `must` line. The child uses its slot, the rejection is memoized by genome
hash and the candidate receives no matches, score or archive offer. Fossil replay refuses a rejected candidate
before ranking. Promotion refuses a rejected proposal before bootstrap, writes no log row and leaves the set
available for another attempt.

→ R-M0-03, R-M0-05, R-M0-12, R-M0-17, AC-M0-07, AC-M0-12, AC-M0-22, INV-3, INV-5.

**D-56 — Measures and checks are owner code.** Approved 2026-12-21.

Measures run in two steps. `summarize` turns case results into stored unit records. `measure` turns unit records
into one number: a records measure does that, and output measures read the candidate's output (D-67). A case names its units. Units carry the tags, and `[niches] by` names a unit tag. Every candidate
runs all train inputs. The score plan fixes each measure's scope and unit tag. The engine draws the resamples and
sends index vectors. Measure files hash to a MeasureId, separate from SimId, in the score key and the fossil.
The vault keeps the resample results so the judge can check the verdict without calling owner code.

→ R-CORE-17, R-SEA-05, R-SEA-06, R-M1-02, AC-M1-05, AC-M1-15.

**D-57 — MVP 1 has its own acceptance criteria and forms of the general rules.** Approved 2026-12-21.

They live in `docs/spec/mvp1/31-rust-engine.md`. The slice table stays in `docs/plan/mvp-plan.md` §2.

→ R-RDM-03, `mvp1/31` §§4–5.

**D-58 — Engine seeds and streams.** Approved 2026-12-21.

Derive keys by SHA-256 over a tag and fixed-width fields. Derive the season seed from the project seed and season
number, then the stream key from season seed, purpose, niche and child number. The purposes are `fresh`, `parents`,
`mix`, `mutate` and `recheck`. Key raw ChaCha20 with the stream key and a zero nonce. Draw `below(n)` by rejection
and shuffle by Fisher–Yates from the top down. The check before the first season and the promotion bootstrap have
separate project-level keys. The bootstrap key also hashes the promotion set and test settings.

→ R-DET-02, R-DET-03, R-CORE-16, R-CORE-20, AC-M1-02.

**D-59 — Thread workers and a separate judge.** Approved 2026-12-21.

MVP 1 uses a thread pool for workers and spawns the judge runner as a binary. The worker process clause applies
from stage 2 (MVP 2). No compiled machine code is read from disk.

→ R-SEC-02, R-SEC-03, R-SEC-04, R-STO-08, AC-M1-09, AC-M1-19.

**D-60 — Spent promotion sets and closed runs.** Approved 2026-12-21.

Import MVP 0's promotion log. Each tested set is spent. Generate a fresh set for the engine. A test closes the run
to further seasons, even on a “no”. Only the same test key may repeat the test.

→ R-M0-17, R-STO-08, R-SEA-09, AC-M1-15, AC-M1-30.

**D-61 — A timeout never decides a winner.** Approved 2026-12-21.

Retry a simulator timeout at most three times. If it persists, stop the run and name the case. A timeout never
removes or scores a candidate.

→ R-CORE-18, R-DET-06, AC-M1-31.

**D-62 — Engine hash tuples (Q-17, engine part).** Approved 2026-12-21.

Derivation version 1 uses the framing of R-M0-16. Hash a versioned ASCII tag such as `sporo/season/v1` or
`sporo/stream/v1`, one zero byte and the typed fields in order with SHA-256. Reject a zero byte inside the tag.
Unsigned integers are four or eight bytes, big-endian. A name is one byte of length followed by that many UTF-8
bytes. Reject names longer than 255 bytes. Write a hash as its 32 raw bytes. Record `derivation = 1` on the season
row and in the fossil pins.

→ R-DET-02, AC-M1-02.

**D-63 — Genome, seed and stream bytes.** Approved 2026-12-21.

Use D-62 framing for these version 1 tuples, in the field order shown.

| Tag | Fields |
|---|---|
| `sporo/plan/v1` | SHA-256 of canonical plan bytes (hash) |
| `sporo/input/v1` | raw RFC 8785 bytes of one input row without `split` (D-70, no length prefix) |
| `sporo/rule/v1` | gene path (name) |
| `sporo/template/v1` | SHA-256 of canonical manifest bytes (hash), SHA-256 of the .wasm (hash) |
| `sporo/body/v1` | template hash (hash), baseline value hash (hash), genome hash (hash) |
| `sporo/genome/v1` | count (`u64`), then name, kind (name `int`, `float` or `choice`) and payload (`u64`) for each gene |
| `sporo/season/v1` | project seed (`u64`), season number (`u32`) |
| `sporo/stream/v1` | season seed (hash), purpose (name), niche (name), child number (`u32`) |
| `sporo/precheck/v1` | project seed (`u64`) |
| `sporo/case-rng/v1` | case seed (`u64`) |
| `sporo/test/v1` | resamples, lower-bound index, minimum gain (binary64 bits), minimum units per stratum, minimum total units, judge version (each `u64`) |
| `sporo/bootstrap/v1` | project seed (`u64`), promotion set (hash), test settings (hash) |
| `sporo/promotion-test/v1` | run id, candidate id, promotion set, test settings (hashes) (D-79) |
| `sporo/fossil/v1` | fossil file bytes without the `id` line and its LF (raw, no length prefix) (D-80) |
| `sporo/sandbox/v1` | runtime and exact version (names), fuel counting, NaN canonicalization, relaxed SIMD, copy-on-write memory initialization, epoch interruption (each 0 or 1 as `u64`), fuel limit, fixed memory limit in 64 KiB pages and aggregate table element limit (each `u64`) |
| `sporo/run/v1` | body, input, senses and sandbox settings (hashes), runtime version (name) |
| `sporo/search/v1` | plan, template, SimId, MeasureId, simulator settings, sandbox settings, input set (hashes), engine version (name) |
| `sporo/season-row/v1` | run id (hash), season number (u32) |
| `sporo/candidate/v1` | season id (hash), niche (name), child number (u32) |
| `sporo/elite/v1` | season id (hash), niche (name), candidate id (hash) |
| `sporo/job/v1` | kind (name), season id and subject (hashes) |
| `sporo/score/v1` | run set, MeasureId and score plan (hashes), judge version (u64) |
| `sporo/no-input/v1` | no fields |

Sort genes by UTF-8 name bytes and reject duplicate names. The payload holds the two's-complement bits of an `i64`,
a zero-extended `u32` choice index or the exact IEEE-754 bits of a finite `f64`, including the sign of zero.

Use the purpose names in D-58. The 32-byte key feeds raw ChaCha20 (RFC 8439 §2.3, 20 rounds) with a 96-bit zero
nonce. The 32-bit block counter starts at zero and never wraps. Read consecutive four-byte groups of the keystream
as little-endian `u32` words.

For `below(n)`, require `1 <= n <= 2^32 - 1`. Zero is an error. Compute `limit = 2^32 - (2^32 mod n)` in `u64`.
Draw one word `w` per attempt, rejecting `w >= limit`, and return `w mod n` on acceptance. For a Fisher–Yates
shuffle of at most `2^32 - 1` items, visit `i` from `len - 1` down to 1 and swap items `i` and `below(i + 1)`.
An empty or single-item shuffle consumes no words.

→ R-DET-02, AC-M1-02.

**D-64 — Simulator protocol v1.** Approved 2026-12-21.

The engine and the owner's simulator speak newline-framed RFC 8785 canonical JSON over standard input and output.
Every message carries a `seq`. The ops, the number rules and the fault table are fixed in RFC 0002 §3 to §5. A batch
that times out is split and retried within the limit of D-61. Tuned numbers go once per process in `load`, then
seeded batches follow (R-CORE-18).

→ R-CORE-18, R-IFC-04, R-IFC-09, AC-M1-04, AC-M1-06.

**D-65 — Project root and manifest lookup.** Approved 2026-12-21.

The project root is the nearest directory with a `sporo-project.toml`, searched upward from the setup file after
resolving symlinks. In v1 the file holds only `format = 1`. `simulate = "<name>"` names
`<root>/habitats/<name>.sim.toml`, with no search path and no fallback. Other relative paths in a setup file, such as
`baseline`, resolve against the root. The manifest has format 1 (RFC 0002 §1, §2). A bare `command[0]` resolves on the
engine's `PATH`; the engine logs the path and hashes the handshake versions. Absolute or manifest-relative programs
are not required, so no machine path enters a file.

→ R-M1-01, R-CORE-19, R-LANG-04, AC-M1-11.

**D-66 — SimId, MeasureId and settings hash, derivation 1.** Approved 2026-12-21.

SimId hashes the listed simulator files, the version and the settings. The settings hash covers the language, its
version and the SDK version from the handshake. MeasureId hashes measure files and declarations, including
`judging.summarize_input` only when present (D-78). It stays separate from SimId. Both
use the D-62 framing (RFC 0002 §2). RFC 0003 records these ids and does not define them.

→ R-CORE-19, R-STO-07, R-M1-02, AC-M1-05.

**D-67 — Measure kinds, scopes and gates.** Approved 2026-12-21.

A measure has a kind, `records` or `output`, and a scope, `all` or `niche` (RFC 0002 §7). A `must` line may compare a
measure with `at_least` or `at_most`. For one candidate the order is checks, train cases, summary, `must` thresholds
over scope `all`, then score lines (RFC 0002 §6). A non-finite value at a gate fails it. The judge re-checks every
gate once on the full promotion records, and a failure is a "no". A non-finite resample counts as gain −∞ and the
vault stores it as `-inf`. The changed-items measure and check (`changes_from_current_*`, `*_changed_at_most`) are
owner-coded `output` code, not an engine built-in.

→ R-M1-02, R-LANG-08, R-LANG-09, R-SEA-06, AC-M1-14, AC-M1-15.

**D-68 — Economy fallback design and freeze rule.** Approved 2026-12-21. D-88 changes the baseline and the
tuning set's use.

The economy habitat is designed on paper in RFC 0002 §10. Its baseline uses closed-form rates plus one time-boxed hand
pass of at most 20 evaluations, on a tuning set separate from train and promotion. The promotion set size comes from
the stated power formula, with δ and σ recorded in the freeze commit. One commit adds `habitats/economy/FREEZE.toml`
with the hashes of every frozen input. No economy run starts unless `HEAD` holds that commit and all hashes match. A
changed frozen input needs a new freeze commit and spends the old promotion set (D-60).

→ R-M1-06, D-18, AC-M1-38.

**D-69 — Case RNG key.** Approved 2026-12-21.

The SDK's `Rng(seed)` and Rust's `case_rng_key(seed)` derive the same 32-byte key with the D-62 hash tuple
`sporo/case-rng/v1` over a single field, the case seed (`u64`). Both use D-63 from that key onward, including
raw ChaCha20 with a zero nonce and counter starting at zero, little-endian `u32` words, `below` and shuffle.

→ R-DET-02, R-CORE-15, AC-M1-02, RFC 0002 §9.

**D-70 — Imported inputs and split ownership.** Approved 2026-12-21.

From anywhere under the project root, `sporo inputs import --split train|promotion <file.jsonl>` creates
`.sporo/store.sqlite` and `.sporo/blobs/` under that root as needed. Parse rows as habitat fixtures. Hash the
canonical row without the optional `split` using D-63, including the case id, seed, input, units and tags.
The input fact references the full canonical row by its plain SHA-256. Set origin to `import` and leave day and
niche empty. The plan will select niches from unit tags. Import passes logical `now = 0` and has no clock.
Inputs with origin `import` or `simulator` store `expires_at = i64::MAX` for no end date. Real inputs, calls and
pains still require an end date (R-STO-05).

Validate the whole file against itself and stored ids before writing. Each case id is a 64-character lowercase
hex digest. Require at least one unit, unique nonempty unit ids within a case and string tags.
Derive case and unit ids and tag digests from the validated row itself. Persist immutable ownership in the
import transaction. Only this transaction may save inputs with origin `import`.
Record the SHA-256 of each unit's RFC 8785 tag object and refuse a changed digest for that unit, even across files.
Refuse a changed input hash for a case, a case or unit in the other split, or a row split different from the flag.
Give each refusal its own code and name the file, line and offending id. Count identical repeats in the same
split once per repeat and report `imported N, already present M`.

Conflict checks compare ids and hashes only. The train reader takes no split argument. By default
`sporo habitat check` runs the same checks on train cases in case id order and directs the user to import if
there are none. Before launching the simulator, refuse explicit `--cases` rows marked promotion or containing
a promotion-owned case or unit id. Check ids even when the row omits its split. Fixtures, baselines and
manifest-listed files cannot come from the promotion directory, project store or its blob directory. Check each
directory independently through symlinks. Collection preserves unexpired input facts and their blobs.

→ R-STO-02, R-STO-04..06, R-CORE-15, R-M1-03, INV-2, AC-M1-29, RFC 0002 §8.

**D-71 — Canonical gene path.**

A gene path is the dotted address of a value in the baseline document, for example `creatures.1.attack`.
Version 1 uses exactly three segments `<table>.<id>.<gene>`. Table and gene names match
`[a-z][a-z0-9_]{0,63}`. An id is a name or a decimal matching `0|[1-9][0-9]{0,14}`. The plan check refuses
paths over 255 bytes or outside this grammar without folding, trimming or normalising. The manifest maps each
item kind to its table explicitly (`creature` → `creatures`). There is no pluralising rule.

The path occupies one `Field::Name` in `sporo/genome/v1`. The rule id is
`hash_tuple("sporo/rule/v1", [Name(path)])`. Value, kind, bounds, template hash and position do not enter it.
An item is the first two parsed segments. Iterate items and genes in byte order (1, 10, 100, 11).
Choice indices refer to the manifest list. Keys using such a genome hash use `body_hash`.
Globals, nested fields, list indices and helper slots can extend paths by adding segments.

**D-72 — Judge, paired test and replay.**

The core's `MeasureSet` port takes checks, chunks of record selections and output measures. The process adapter
implements it, and tests can supply an in-memory table. The judge depends only on the core. A port error stops
evaluation as infrastructure failure (D-61).

Run checks before simulation, then threshold gates over all records with inclusive bounds. Score overall and in
every niche, in plan order within `less` then `more`. A niche line uses all rows overall and the matching rows in a
niche. If any line is niche-scoped, refuse a declared niche with no units as a setup error naming the niche
before calling any measure. A non-finite measure, normalized value or score anywhere fails the gate. Only
the gate check constructs a survivor. Rank by higher score (both signs of zero tie), then fewer distinct items
with changed genes (D-71), then smaller genome hash. The engine compares genomes to count items.

Compute the train baseline once. Refuse a failed baseline gate by name. For each score line overall and in every
niche, a zero baseline (including `-0.0`) requires `scale`, and a positive one refuses it. Refuse a negative baseline
with or without `scale` because dividing by a negative value reverses the direction of improvement. Name the line,
scope and baseline value in the setup error. Candidate values and `must` thresholds may be negative. On the full
promotion records recheck all gates before sampling. A failed gate or undefined score gives a “no” with the reason.
An undefined resample gets gain −∞.

Plan check reads only unit counts. Without a store or promotion inputs it reports sizes unchecked and creates
nothing. Otherwise require at least 20 distinct units per declared stratum (including empty strata) and 60 total.
The paired test always enforces both limits and requires matching unit ids and tags. Strata are niche values in
name order, or one group without niches. Within each, order units by id. Use one D-58 bootstrap stream, drawing
`below(len)` once per slot, stratum by stratum for each resample. Both sides receive identical selections in
chunks. Chunk size has no effect. Evaluate output measures once per side.

Use judge version 1 and the D-63 test settings tuple (10000, 500, 0.05, 20, 60, 1). Sort gains ascending and
require the gain at zero-based index 500 to exceed 0.05. The canonical JSON matrix is an array of rows in draw
order. Each row is `[pairs, gain]`, with one `[baseline, candidate]` raw pair per score line in scoring order.
Encode non-finite values as `"nan"`, `"inf"`, `"-inf"` and undefined gains as `"-inf"`. Replay with the plan alone
recomputes gains and verdict, refusing a wrong row count or any gain mismatch.

→ R-M1-02..05, R-SEA-06, R-SEA-09, R-STO-08, AC-M1-14, AC-M1-15, AC-M1-33, AC-M1-34.

**D-73 — Supplied streams, variation and saved niche archives.**

MVP 1 uses pure Rust functions in `sporo-organs` for seed, population, breed and niches. The judge owns thrive
and `sporo-grow` owns growth and maps plan bounds to the same paths as the baseline. Introduce the organ trait
and registry with the first organ that needs them. The judge and archive share the core's D-72 order and offer
interface. Only the gate constructs a survivor. Check each offer's genome hash and changed item count against
its genome. Store either sign of zero as positive zero.

Take a frozen archive per niche in UTF-8 name order. Without declared niches use the empty name and overall
scores. Number children from zero. Season zero starts each niche with the baseline, no parents or draws, then
fresh children. In later seasons refuse an empty archive, breed first and reserve the last two slots for fresh
children. A fresh child has the baseline as its one parent and mutates with `fresh` alone. The caller supplies
D-58 streams by purpose, niche and child. Organs never derive keys.

Rank the niche's k elites by local score with D-72 ties. Keep the first
`min(k, max(2, ceil(k * parents_top_pct / 100)))`. Use D-51's `parents` draws and record both hashes in draw
order, including repeats. In D-71 item order use one `mix` draw of `below(2)` per item, even for equal genes.
Take every gene in the item from that parent.

For bred children use `mutate`. Require integer genes inside their limits and identical paths in genome and
bounds. Visit genes by item then gene in byte order. On each `below(100) < mutate_pct`, immediately draw
`below(2)` (zero down, one up) and `1 + below(S)`, even for S = 1. With no selection draw one index
`below(gene_count)` then direction and step. Compute
`S = clamp((max - min) * mutate_step_pct / 100, 1, 2^32 - 1)` in signed 128-bit integers, with `mutate_pct` in
place of an absent `mutate_step_pct` (D-90). Clamp to the bounds.
An unchanged child takes its slot without another draw.

One update covers one season number and one seed across all niches. The season must be later than every
incumbent's birth season. Validate the baseline and each offered genome against the plan's path bounds.
Refuse the whole update on any error, including duplicate slots. Apply offers to their birth niche in child
order. With N baseline items use cell
`min(changed * 10 / N, 9)`. Fill an empty cell or replace its holder on a strictly better local rank. Identical
genomes keep the incumbent or earliest offer. Propose the best overall elite by D-72, breaking identical ties
by earliest season, niche name and child number.

Save one RFC 8785 object with `format` 1, `organ` equal to `niches` and `archives` keyed by name and cell.
Each elite carries genes, overall and local scores, changed count and birth (season, seed, niche, child, kind
and parent hashes). Write large integers as decimal strings. The 32-byte D-63 season seed is a hash encoded
as exactly 64 lowercase hexadecimal digits. Check format first, then organ, schema, canonical bytes, plan
names, baseline paths, integer gene bounds, changed counts, cells, finite scores, birth niche, unique birth
slots and one seed per season across all niches.

In format 1 only `niches` has state. The season row's `organ_state_hash` is SHA-256 of the exact canonical
`niches` bytes and references that blob directly. A second stateful organ requires a format change to
introduce a map from organ names to state hashes.

→ R-M1-04, R-ARC-06, R-SEA-03, R-SEA-07, R-ORG-04..08, R-ORG-11, R-IFC-09, AC-M1-16, AC-M1-36.

**D-74 — Season identity, progress and reuse.**

1. The search id in D-63 separates runs whenever any of its eight fields changes. Season, candidate,
   elite and job identities descend from it. Season seeds still derive from project seed and season number.
2. Planning inserts an immutable season fact. Its canonical primary object contains `format` 1, `derivation` 1,
   the search fields and `season_no`. Freeze the same train set for the run, canonical `{}` for senses
   and the starting niches hash (empty archives for season zero).
3. A separate immutable fact keyed by season id points to the resulting niches blob. Current elites link to
   that fact and the next season starts from that blob.
4. Progress alone moves by transactional compare-and-set through planned, started, born, grown, tested,
   scored, observed and closed. Reserve slept and proposing. Write blobs, insert missing facts and finish
   statuses before advancing. A losing driver reads progress again. Plan the following season before
   closing unless this was the last. Once the final season is closed, preparing and driving the same run
   writes nothing, even if collection has removed earlier seasons.
5. The input set is a canonical array of train input hashes in case id order. The listing port reveals
   no promotion hashes, rows or counts.
6. Start with a keyed baseline job through grow, simulation and judging. A failed gate names the failure
   and stops before birth. Season zero child zero reuses that work. Before planning, check the SHA-256
   of the supplied baseline bytes against the compiled plan's `baseline_hash` and parse them. Keep the raw
   document for growth. Encode large integers once for simulator identity, checks, measures and recordings.
7. Parameter growth reads no case. Use the empty no-input tuple and empty senses snapshot. Save canonical
   tuned output (`ok`) or failure reason (`gate`), actual fuel and the canonical array of rule ids as a trace
   blob. A simulation uses the output hash and the input's row hash.
8. Store the exact preimages of body, simulator and settings hashes, including tuple framing where used.
   The plan fact references the canonical JSON baseline document as a blob after encoding large integers.
   Its `baseline_document_hash` is the digest in each body preimage. The compiled plan's `baseline_hash`
   still names the original file bytes.
   Hash canonical objects containing only `seed` and `baseline_hash` for the body plan and only `must`,
   `less`, `more` and `niches` for the score plan. Population, breeding and run settings affect neither.
9. One test job runs owner checks before any simulation, then the first five train cases in order (or all
   if fewer), then the rest. Use cached results throughout. Apply thresholds only to the full set (D-67).
   Save the missing results of each step as one batch, preserving case order (D-77).
10. Before simulation derive the run set from the baseline and candidate output hashes, input set hash,
    SimId and settings hash (D-77). Store that canonical blob. The score's primary blob records measure calls and replies,
    including failures. Save `pass` or the gate reason and the normalized vector. At scoring run the judge
    again against the recording, refusing missing or different calls. Only the judge creates survivors.
    Every recorded measure number and every vector component is a string `f64:` followed by exactly
    16 lowercase hexadecimal digits of its binary64 bits, most significant first. The same encoding
    preserves signed zero, subnormals, infinities and NaN payloads. D-72's export encoding stays separate.
11. Observe in niche and child order. Save updated archives, publish each member as Current with rank
    starting at zero, best first, and retire previous elites. Status writes tolerate repeats. Bred children
    name parent candidates from the archives. Fresh children descend from season zero child zero of their niche.
    From MVP1.15 an elite also links its body run and score, and the baseline's (D-82).
12. After D-61 retries the claimed job goes directly to Failed with an `infra failed` decision. Report the
    case and stop at the current step. Resume without scoring or dropping the affected child on error.
    Invalid growth input is an engine fault. Release claims on driver errors. A new drive requeues a
    Failed job with its attempt number intact, so the next claim produces a distinct decision id.
13. A season row with progress other than `closed` or `abandoned` keeps all search facts across all runs and their
    referenced blobs reachable (R-STO-04). This includes seasons, their resulting states, candidates,
    genomes, plans, runs, result batches, units, scores, elites and builds. Pins keep their usual meaning.
    Ordinary roots apply after the last open season closes or is abandoned (D-75).
14. All fact inserts compare both primary blob hash and payload on duplicate keys (R-SCL-02).
    Check individual case results for conflicts within and across batches as well (D-77).
    A conflict stops the drive without a gate or infrastructure decision. Engine version belongs to
    search identity and stays off shared plan rows. Genome rows contain only the hash and canonical genes.

**D-75 — Workers, recheck and released runs.**

Items 3 through 5 were decided by the owner on 2026-12-22.

1. The driver claims jobs, loads their inputs and cached facts, saves each smoke or remaining batch as
   it arrives and finishes the claims. For each nonempty batch the driver makes all blobs durable
   before committing the batch and its case index in one transaction (R-STO-03).
   Workers grow, simulate and judge through ports. They have no
   store, blob, queue or log handles. Ring 2 calls the core pool port. Ring 4 supplies scoped threads.
   Within a step, equal genomes wait for the first job and reuse its work.
2. `--workers N` takes a positive integer and defaults to available parallelism (narrowed by D-85). Counts and delivery
   order enter no hash, row or result. On failure stop dispatch, drain and save running work and return
   the earliest failure in job order. A panic is an error and releases the claim.
3. Between testing and scoring, ignore batch boundaries and enumerate distinct (output, case)
   result keys in niche, child and case order, taking the first occurrence, including cache hits.
   Shuffle without replacement using the
   season's `recheck` stream (empty niche, child 0). Take 1% rounded up, at least 20, capped at the
   population. Run one fresh process per sampled output on the pool. Compare canonical result bytes.
4. The first difference in sample order permanently stops the run. Log `simulator diverged` on the
   season under a `recheck` job for the result key. Retain the result key, case and both results with the season.
   Report the season and case again on restart before simulation. A timeout is infrastructure failure
   (D-61). Changing the simulator changes SimId and the run.
5. `sporo run abandon` takes a full 64-digit run id. In one transaction mark all open seasons
   `abandoned` (possibly two at handoff), log `run abandoned` and retire the run's Current elites.
   This terminal stage is reachable only by this command. Fence racing advances and new plans.
   Refuse unknown and completed runs without writes. Repeating abandonment succeeds without writes.
   Refuse any further search for that run. Ordinary roots apply when no open season remains.
6. Apply plan checks including promotion unit counts only. Before starting season zero shuffle train
   cases with `precheck`, take up to 20 and run the baseline twice in fresh processes. Name the case
   and refuse a mismatch. Skip this check after the season starts.
7. Each new queue starts attempts above the highest logged attempt for the job in that season.
   Appending the identical decision again succeeds. A different decision under the same id conflicts.
   A recheck then reads the log again and uses the next attempt. If logging a job's infrastructure
   failure conflicts, report the original failure.
8. The CLI reads the clock once per command and supplies `now` to the driver.
9. Fast mode prints the run id, one line per season, then the best elite's candidate id and score.
   Search writes only under `.sporo/`. Promotion and fossil proposals belong to subsequent slices.

**D-76 — The first full card run uses 25 seasons.** Approved 2026-12-22.

`examples/cardgame_short.toml` is `examples/cardgame.toml` with `seasons = 25` and no other change. MVP1.18 runs it
in place of the 100-season file, which stays as MVP 0 left it. The season count is part of the plan, so a
100-season run is another run. It can reuse stored match results. Report the best score of each season to show whether the
search was still improving when it stopped.

→ AC-M1-11.

**D-77 — Store simulator results by batch.** Approved 2026-12-22.

1. One fact covers one run output, SimId, settings hash and ordered list of case row hashes. Its key is
   SHA-256 of the ASCII bytes `sporo/result-batch/v1` followed by those raw 32-byte hashes in order. Its
   blob starts with that key, then each canonical result in case order prefixed by its big-endian u64 byte length.
2. Keep the D-21 case key unchanged. A small group row holds its output, SimId and settings hash. Index cases by
   (group, raw case row hash, batch) with a position, without a rowid. Group and case hash determine the result key.
   Hashed result keys scatter over the whole index and slow every save as the store grows, while a
   new output's group adds its rows together at the end.
   Look up each requested case across all batches of its group, including after a changed input set or partial smoke run.
   Only batches have facts, producer links and blob references. Group rows outlive their batches.
3. Under the writer lock compare canonical bytes for repeated case keys within the batch and against stored
   results. Equal bytes succeed even across different batches. A conflict rolls back the whole transaction.
4. Runs, unit records and scores reach batches. The ordinary roots, pins and open seasons retain them (R-STO-04).
   Neither a unit table hash nor a score key covers run keys or batch boundaries, so every save adds its current sources
   as links. Links to collected sources no longer count.
   Collecting a batch removes its index entries atomically. An overlapping batch keeps serving a shared key
   until its last copy is collected.
5. Store canonical JSON with `baseline` and `candidate` output hashes, `inputs` (input set hash), `sim` (SimId)
   and `settings` (settings hash). The input set fixes the ordered case rows. Together these five hashes
   determine both lists of result keys by R-STO-07, so the score key needs neither list nor the batch boundaries.
6. D-75 samples distinct case keys in the same order with the same draw and names the case key on divergence.
7. Store layout 2 rejects earlier layouts by version before reading their tables. There is no migration.

→ AC-M1-12, AC-M1-13, AC-M1-17, AC-M1-18, AC-M1-36.

**D-78 — Select case input fields for summarizing.** Approved 2026-12-22.

The optional `judging.summarize_input` array lists distinct top-level field names. Reject repeats, non-strings
and non-arrays with SP0075. Supply just those fields to `summarize`, an empty object for an empty list and
the whole input when absent. A missing field is a setup error naming the case and field. Apply this in train,
habitat check and promotion. Include the array in MeasureId declarations only when present. SimId and protocol
version 1 stay unchanged. The card habitat reads only `ids` and `numbers`.

→ AC-M1-05, AC-M1-06, AC-M1-34.

**D-79 — Judge runner, vault and test keys.**

1. **Cap.** The crate `sporo-promotion-cap` has no dependencies and defines `PromotionCap` with a private field and a
   public constructor. Only `sporo-judge-runner`, `sporo-store-fs` and `sporo-store-sqlite` may depend on it, in any
   kind of edge. The store crates import the type privately and never call the constructor. Nothing re-exports it.
   Every function that returns promotion row bytes, a vault file or the listing of a set takes `&PromotionCap`.
   `MetaStore::keys` and `read` may show an input's hashes. The shared `Folder` refuses to open the vault under any
   path: it checks the resolved name, and a marker file in the vault covers a link to another folder.
2. **Vault.** `.sporo/vault/` holds promotion rows and test outputs, named by hash. Import writes promotion rows
   only there, through a handle that cannot read. Generic writes refuse a promotion input. The input fact stays in
   SQLite. Collection sweeps a promotion row from the vault once its end date and the grace period have passed,
   sweeps older shared copies as orphans without touching their facts and never removes a test output. Importing
   the same file again restores missing or damaged rows and still counts them as present. Until then the runner
   refuses the set. A file left by an interrupted import or test stays. Repeating the command uses it again.
3. **Store.** Claims and results live in tables added to layout 2 when a store opens. They are immutable by trigger.
4. **Set.** The promotion set is every unexpired promotion input that no test claimed or spent, in case id order. Its
   `InputSetHash` follows D-74 item 5. A row is spent if its top-level `input.set_hash` string is in
   `promotion_tests` or if it has a unit of a claimed input. Import refuses a file with a new spent row (SP0059 with
   file, line and case id) and changes nothing. A stored row can become spent later, for example through an imported
   log. The set then skips it. If every unclaimed row is spent, or if the set's own hash is in `promotion_tests`,
   refuse with SP0059 until fresh rows are imported. A row that lacks a `summarize_input` field is a setup mistake
   and refuses the whole set (SP0079). Import records each row's units and `set_hash`, so plan check skips the same
   rows without reading one. In an older store it counts them until a reimport. With no fresh unit it reports the
   sizes as unchecked.
5. **Test key.** `sporo/promotion-test/v1` in D-63.
6. **Claim before test.** First check everything that can be refused: the run is finished and not abandoned, the
   candidate belongs to it, SimId, MeasureId and settings match, the sizes suffice and nothing is spent. Both
   simulator processes prove their identity here and receive no case. Then one transaction stores the key, run,
   candidate, set, settings, frozen inputs and their units. Only after it commits does a promotion case reach the
   simulator. The claim spends the set and closes the run even if the test then crashes. A run has one claim at most.
7. **Repeat.** A claim without a verdict runs again only under the same key and on its frozen inputs. If one of them
   has expired, refuse (SP0085). That run stays closed without a verdict. A claim with
   a verdict starts no owner process and reads no input: recompute the verdict from the vault matrix and refuse a
   difference. A repeat adds no row. Refuse another candidate of a claimed run. Another run never sees claimed inputs.
8. **Verdict.** After the vault files are durable, one transaction inserts the `promotion_tests` row (`pass`, `fail`
   or `undefined`) and the vault hash of its record. The canonical record holds `format` 1, the key and its four
   fields, the plan and matrix hashes, the unit count, verdict, `lower`, `whole` and the reason if undefined. The
   plan bytes are in the vault too. `whole` is the gain on the full set. An undefined test has no matrix and both
   numbers are −∞, like an undefined resample (D-72). If two runners race under one key, the first record stands
   and both report it.
9. **Closed run.** For a claimed run the store refuses a new season, a stage advance and abandonment, in the same
   transaction as the write. Changing `seasons` is another run (D-74) and needs a fresh set.
10. **Process.** `sporo` spawns `sporo-judge-runner` from its own directory with only `PATH` and the temp directory
    variables (and the system root on Windows). `PATH` is there to find the simulator's command as the search did.
    One canonical JSON request goes in: `format`, `action` (`check` or `test`), `root`, `simulator`, `run` and, for
    a test, `candidate`. One reply comes out: `ready`, `no_inputs`, `refused` with a category, or `tested` with the
    verdict, `lower`, `whole` (D-74's `f64:` encoding), unit count, set hash and test key. It has no text field.
    The CLI turns each category into its message (SP0059, SP0067, SP0068, SP0076 to SP0085). The runner writes
    nothing to stderr and keeps the details of a refusal in the vault.
11. **Own simulator.** The runner starts one process for the baseline and one for the candidate, each in an ordinary
    scratch directory. Nothing they receive names the split, the judge or the vault. Plan, baseline document and
    both tuned outputs come from the store by hash. The manifest must match the plan's `manifest_hash`. D-61 and
    D-78 apply as in the search. The messages come in the search's order: owner checks, two simulate steps, the
    summary, then measures. A refused check simulates nothing on that side and makes the test undefined. No result
    reaches the shared store.
12. **`sporo run`.** Derive the run id first. If no test claimed the run, check the promotion sizes (SP0067, SP0068)
    before writing anything. The next set's sizes never stop a claimed run. After preparing the run send `check`,
    which stops an unusable set before the first season. The search learns only whether to go on. After the last
    season send `test` for the best candidate and print
    `promotion pass|fail|undefined lower <n> whole <n> set <hash> test <key>` or
    `promotion not tested: no fresh promotion inputs`. All four exit with 0. Running a tested setup again writes
    nothing and prints the same line. One exception: after a `pass` it may finish or restore the fossil
    (D-82).

→ R-M1-03, R-M1-05, R-STO-01, R-STO-04, R-STO-08, R-SEC-04, AC-M1-13, AC-M1-15, AC-M1-19, AC-M1-30.

**D-80 — Engine fossil format 1.** Approved 2026-12-22 (RFC 0003 §1, §2).

The engine's fossil is `<root>/fossils/<simulate>-<id>.toml`. Its first table is `[engine_fossil]` with `format = 1`, a
sequence of its own beside MVP 0's `[fossil]`. RFC 0003 §1 fixes the fields. The file has one spelling, set by the
format and not by a TOML library, and a reader refuses any other bytes. `id` is `sporo/fossil/v1` (D-63) over the file
without its `id` line. `bundle_hash` is the SHA-256 of the whole file. Real numbers carry exact bits and a printed
form, and only the bits are compared. `[changes]` lists the genes that differ from the baseline. Any new key, value of
`kind` or `guarantee`, or blob role raises the format and needs an RFC. This is stricter than RFC 0001. The file never
holds a signature: a later engine signature over `bundle_hash` is a separate file. No date, host, path, worker count,
case id or unit id enters the file.
→ R-IFC-07, R-IFC-09, R-M1-07, INV-1, AC-M1-20, AC-M1-28.

**D-81 — Bundle format 1.** Approved 2026-12-22 (RFC 0003 §3).

A `.sporo-bundle` file is one canonical JSON header line, then the fossil and the blobs of `[blobs]` in fixed order
with nothing between them. The blobs are the plan, baseline, genome, template manifest and component, the simulator
and settings preimages of D-66, and the output. The header is at most 64 KiB and the total at most 256 MiB, both
checked before allocating. A fossil file, alone or in a bundle, is at most 4 MiB, checked before it is parsed and before
the promotion test (amended 2026-12-22). The bundle leaves out train data, recorded measures and the owner's simulator files. So it
proves the body, output and ids, while the measures and the promotion result are recorded, not proved. Git holds only
the TOML file. A bundle is made on request.
→ R-IFC-09, R-M1-07, R-SEC-08, AC-M1-20.

**D-82 — Fossil creation, retention and commands.** Approved 2026-12-22 (RFC 0003 §4, §5).

1. **Before the test.** After the last season build and check every part except `[promotion]` and the id. A failure
   stops before the claim, so the promotion set stays unspent.
2. **After a `pass`.** Save the fossil blob, insert its row as Proposed, then publish the file by a synced temporary
   file and a rename that never replaces. A repeat of the same run finishes a crashed step. It never moves a row's
   status back and never touches a file with other bytes. `fail`, `undefined` and an untested run write no fossil.
3. **Retention.** The row links the run's whole history: candidate, every body run and score of its seasons, the
   states after each season and every named blob. The links are fixed at the first insert. The blob list lives in the
   fact's payload, so store layout 2 stays.
4. **Commands.** `sporo fossil check <file>` reads a fossil or a bundle, derives its hashes from the file's own pins
   and grows the output again. It writes nothing and never starts the simulator, a measure or the judge runner.
   `sporo fossil export <fossil> <bundle>` runs the same check first. There is no import.
→ R-M1-05, R-M1-07, R-STO-03, R-STO-04, R-DET-14, INV-2, INV-4, AC-M1-20, AC-M1-37.

**D-83 — Season replay.**

1. **Input.** A replay takes the season id, read-only stores, the body template and the running engine's version. The
   plan, baseline document and search fields come from the season's own rows. It has no simulator, measures, job queue
   or way to write, and its template cannot grow a body. The template gives only its hash, its settings, and the first
   genome with its bounds.
2. **Refusals, in order.** Another engine version, from the season row alone. An unknown `format` or `derivation`.
   Another template or sandbox hash. A run id or season id that the row does not give again. An abandoned or
   unfinished season. A logged divergence, or a decision kind the engine does not know. `infra failed` and
   `infra retry` are the history of retries and are ignored. A closed season of a run abandoned later replays.
3. **Comparison.** Derive the children, scores and archives again, with the judge on the recorded measure calls.
   Compare each row it derives with the stored one: the plan, the season, the children and their genomes, the scores
   with the baseline's, the state after the season, its elites, and the next season. Rows are found by their derived
   keys. The first difference refuses the replay and names its key. A replay does not look for extra rows. They cannot
   change the winners, because the state after the season decides them.
4. **Collected rows.** A row or blob that is missing, expired or damaged refuses the replay and is named. Nothing is
   grown again. Three rows may be missing, in any season: the next season's, a child's candidate row, and its genome's
   row if the candidate row is missing too. A candidate row keeps its genome's row, so collection never takes the second
   alone. A fossil keeps only its own candidate (D-82 item 3), and the season's state and streams give both rows again.
   A Current elite keeps its candidate, so that one is required. An elite row shares its blob with the state after its
   season, so collection takes both or neither, and a missing elite row is refused. The body run and score of every
   child are always required. Once no season is open, collection leaves them all only for a run with a fossil.
5. **Result.** The state hash and the winners by niche and rank, each with its candidate id and its score in that
   niche. There is no command yet.
→ R-QA-06, R-DET-12, R-DET-14, R-STO-04, R-STO-05, R-M1-07, AC-M1-21.

**D-84 — `why`, `diff` and `debug`.**

1. **Candidate.** Each command takes a CAND: a full 64-digit candidate id, or the path of an engine fossil or bundle,
   which names its candidate. Only the file's format is checked, not its pins or parts. The commands run inside a
   project, open `.sporo/` read only, write nothing and never start the judge runner. They work for unfinished, closed
   and abandoned runs. Like a replay, they refuse another engine version, template or sandbox, and a season row that
   does not give its own ids. They ignore the stage and the decisions log. A missing, expired or damaged row or blob
   refuses and is named, except where stated below. A candidate with no body run yet, or no score after a body that
   grew, is such a missing row. `why` judges a score's recording again, as `diff` does, so a gate that the recording
   does not give is refused. All text from a file, a store or a guest is printed with its control characters
   escaped (R-SEC-08). The codes are `SP0099` (cannot explain or compare, another engine version included), `SP0064`
   (template or sandbox), `SP0100` (not a train case), `SP0101` (`debug` differs from the store) and `SP0077` (the
   simulator or its manifest changed).
2. **`sporo why CAND [PATH]`.** Prints the candidate, run, season, niche, child, kind, parents and gate result. Then
   the rules of the recorded trace of its body run, in trace order: gene path, baseline value, value. A rule hash is
   turned back into a path with the D-71 rule id over the genome's paths. A hash that fits no path refuses as
   damaged. Without PATH only the rules whose value differs from the baseline are listed, with the count of the others.
   With PATH (an item `creatures.17` or a gene `creatures.17.attack`, whole segments) every rule under it is listed,
   and a path that matches nothing refuses. Each changed value names its origin: the earliest candidate in the
   unbroken line of ancestors that hold this value, with its season and kind. With two parents holding the value,
   follow the first in parent order. If no present parent holds it and one parent's candidate row or season row is no
   longer in the store, name the oldest one found and say that the line is cut there. Forces, trails and rumors do not
   exist in MVP 1, so nothing is said of them.
3. **`sporo diff [LEFT] RIGHT`.** Without LEFT the left side is the baseline of RIGHT's run. (MVP 1 has no live
   fossil. From MVP 2 it is the default left side.) Both must share the SimId, settings, MeasureId, score plan,
   baseline document and train input set. Otherwise refuse and name the first part that differs. An answer is the
   stored canonical simulator result of one train case. Print:
   - how many answers changed (unequal canonical bytes) out of the cases stored for both sides, and how many of the set
     are missing on either side (a gate can stop a candidate early);
   - the 5 biggest changes. Flatten both results to leaves by JSON path (`a.b[0]`, an empty object or list is a leaf,
     `$` is a result that is one value). Per leaf the change is |a - b| divided by that leaf's range over all compared
     answers of both sides if both are numbers, 0 if equal, and 1 otherwise, including a leaf present on one side
     only. The size is the sum in path byte order. Sort by size, larger first, then case id. Print the case id, the
     size and each changed leaf `path a -> b`;
   - per scope (overall, then niches in name order) the side's score, and for each score line the baseline, left and
     right value. A side that a gate refused has none;
   - gates: the gate result of each side, and whether it newly passes or newly fails. Pains arrive in MVP 2;
   - cost: body fuel of each side.
   The numbers come from the recorded measure calls judged again (D-83 item 3), so no simulator starts.
4. **`sporo debug CAND [CASE]`.** Grows the body again under the run's pins. Prints the outcome, whether output, trace
   and fuel equal the stored run, and the fuel profile. On a trap, fuel or memory stop it prints the last rule reached
   and the guest backtrace, innermost frame first, with demangled function names and module offsets. The host reads
   the fuel left at each `trace` call: the fuel since the previous call belongs to the rule named by the call, and
   what follows the last call is listed as `after the last rule`. The parts sum to the total. Print the 10 largest
   rules (ties in trace order), one line for the rest, and the part after the last rule. With CASE, a train case id of
   the run, it also runs that case once on the stored output in a fresh simulator process with the run's SimId and
   settings, prints the result and compares its canonical bytes with the stored one: `same`, `not stored` or
   `different`. A body with no output runs no case. Any difference from the store, in body or simulator, is an error
   exit after the report. So is a simulator that fails: the rest of the report is printed first, and the error names
   a body difference as well as the failure. A case that is not in the train inputs gets one message whether or not
   it is a promotion case, and nothing is looked up under promotion.
5. **Promotion.** If the candidate's run was tested with this candidate, `debug` prints only the category (`pass`,
   `fail`, `undefined`, or `no verdict` for a claim that crashed) and the number of units. No other promotion field,
   id, value or reason leaves. `why` and `diff` print nothing about promotion. No promotion input's row is read.
6. The results of the three commands do not depend on time or worker count (INV-1): the same store prints the same
   bytes. Expiry is the one exception, because an expired row refuses.
→ R-ARC-04, R-ARC-07, R-ARC-08, R-SEA-12, INV-1, INV-2, R-SEC-08, AC-M1-22.

**D-85 — Measured sizes, the pinned Python, the golden runs and the card search workflow (Q-12).**

1. **Measurements.** `engine/measurements.toml` holds them in integer microseconds, with the OS, the CPU type and the
   core count and no host or path. `cargo bench -p sporo --bench measure` writes it from the card habitat, the
   number-tuning template and the train rows, taking the best of several repeats.
2. **Defaults.** One job stays one child (R-SCL-04): a child's sandbox and simulator starts are under a quarter of its
   worker time, and each child needs its own simulator process, so a larger job would share none of them. The default
   of `--workers` is `min(available parallelism, 1 + worker time / driver time)`, at least 1, both per child. Driver
   time is loading the job and saving its batches and score. The formula is a chosen trade-off: it is the first count
   at which a child's share of the worker time is below the driver time (124 ms against 142 ms, so 7). The driver works
   in waves (one job per worker, then wait for all), so a child takes about driver time + worker time / workers.
   Estimated from the committed numbers, not timed, that is 266 ms at 7 workers and 156 ms at 60. More workers still
   help, by less each time, at the cost of cores and memory. The binary reads the committed file, and `--workers N`
   sets another count. This narrows the default of D-75 item 2.
3. **Python.** Golden runs, the card search and the measurements use CPython 3.12.10, the last 3.12 that
   `actions/setup-python` offers on macOS arm64 and Ubuntu 24.04. It has none for Ubuntu 26.04, so CI names
   `ubuntu-24.04`. SimId includes the version the SDK reports (D-66).
4. **Golden runs.** Two, each with one and with four workers, compared byte for byte with a fixture on Ubuntu 24.04
   x86_64 and arm64 and on macOS arm64: a made-up project that writes a proposed fossil, and a tiny cut of the card
   setup with no promotion rows. Fixtures hold seasons and organ states, elites and scores, with blobs by hash, and no
   field with a clock value. They change only by hand, with `SPORO_WRITE_GOLDEN=1`, which also fails the test.
5. **Card search.** `.github/workflows/card-search.yml` runs `examples/cardgame_short.toml` (changed by D-87 and D-89) with one
   and with four workers on Ubuntu 24.04, keeps each store as an artifact and compares the two with
   `.github/scripts/compare_stores.py`. It is started by hand, or by a push to the branch `card-search`, and can go on
   from an earlier run's stores. The promotion set is deleted before the search, so the promotion test is never run
   there (D-60).
→ R-SCL-04, D-40, D-66, D-75, AC-M1-23, AC-M1-24, AC-M1-28, FF-4.

**D-86 — First card run and the component rebuild check.**

1. **Card run.** The 25-season run gave the same elites, scores and organ states with one and with four workers on
   Ubuntu 24.04 x86_64. Its best elite scored 0.102 on the train set. On the first fresh promotion set (seed 3) it
   scored 0.041 with a lower bound of -0.024, and a pass needs a lower bound above 0.05. The verdict is "no", so there
   is no fossil, the set is spent and the run takes no more seasons (D-60). AC-M1-24 stays open until a later run
   passes on another fresh set.
2. **Rebuild check.** The rebuilt component is compared section by section, and only the content of a core module's
   `name` section may differ (`.github/scripts/compare_components.py`). Those symbol names hold crate hashes that depend
   on the path of the checkout. At some paths the hashes also reorder functions, which the check refuses, so an audit
   rebuild uses the CI runner's path. The committed file must still match the hash in `template.toml` exactly.
   Build the next version of the component at a fixed path and compare every byte again.

→ AC-M1-10, AC-M1-24, D-60, D-85.

**D-87 — The second card run uses 120 train decks and 120 promotion decks.** Approved 2026-12-23.

1. **Measured reason.** The first run (D-86) fitted its 30 train decks: its best candidate scored 0.102 on them, 0.041
   on the promotion set (lower bound -0.024) and about 0.01 on 240 other decks. On 56 of its candidates, the
   correlation between a train score and the score on 120 unseen decks was 0.53 for 30 decks with 4 matches per pair,
   0.64 for 60 with 2, 0.77 for 60 with 4, 0.81 for 90 with 2, and 0.90 for 120 with 2 or with 4. The mean distance
   from score to lower bound was 0.060 with 60 promotion decks and 0.043 with 120, with 2 or 4 matches per pair alike.
2. **Wide sets.** `habitats/locm/export.py --wide` writes a train and a promotion set of 120 decks each, 40 for each
   play style, with every pair played twice, once with each deck first: 14 280 cases. Both use streams of their own
   (`locm/wide/v1`). The train seed is 1 and its hash is committed. A promotion seed is at least 4. No promotion deck
   is in a train set or in the public or spent set, and no match seed is in a train set. The default export is
   unchanged, and the exporter is not part of the simulator, so SimId stays.
3. **Setup and size.** `examples/cardgame_wide.toml` is `examples/cardgame_short.toml` with
   `matches_per_season = 14280`: 25 seasons and a population of 20 as before. For this habitat, this replaces the
   60-deck promotion set of D-35 and the 30-deck train set and match counts of D-36.
4. **Unchanged.** The test rule, its confidence, the minimum gain, one test per set and D-35's count of attempts stay.
5. **Order of the run.** First the search in CI. Then score its winner on scratch decks drawn from seeds that are
   never used for a set. Then the owner decides on the promotion test. The scratch score only decides whether to
   test. It never changes the candidate, the plan or the search.
6. **Result.** The search gave the same elites and scores with one and with four workers. Its best elite scored 0.026
   on the train set, below the 0.05 a pass needs, so the promotion test was not run and no promotion set was made.
   AC-M1-24 stays open.
→ AC-M1-11, AC-M1-24, D-35, D-36, D-60, D-85, D-86.

**D-88 — The economy habitat simulates Particle Clicker.** Approved 2026-12-23.

1. **Game.** MVP 1's second habitat models the rules and published numbers of Particle Clicker (MIT, commit
   `d6762d54eced10cca613262072fe5b44d157aa38`) in integer arithmetic. No art or text is taken, and tiers are named by
   number. The licence text goes in the habitat folder and one line in `NOTICE`. The baseline is the published numbers,
   so nobody tunes it by hand.
2. **Genes.** Up to 38: the start cost and rate of 8 workers, and the start cost and reputation of 11 research tiers.
   Each is a step from 0 to 20 where 10 is the published number and one step is about 15%, so a value spans 0.25x to
   4x. Cost growth factors and upgrades are fixed. A tier that under 10% of the tuning players reach is a constant,
   not a gene.
3. **Players.** `clicker`, `idler` and `planner`, each over 2 days, with one random draw a day (RFC 0002 §10). The game
   earns nothing while its page is closed.
4. **Goals.** `less longest_wait_share` (weight 4), `less unlocks_missed` (2) and `less changes_from_published` (1).
   They are Sporo's own: the authors state no targets. A pass means "the search improved these stated goals for these
   simulated players", never "the game is better".
5. **Selection.** Every score line has scope `all`, so each niche keeps its elites by the overall score. `niches` by
   `player_type` still gives the strata of the test.
6. **Sets.** The train and promotion sets hold 3 000 players each, 1 000 of each type. A pilot measures σ, and above 1
   the promotion set is 9 000. The pass rule is unchanged. A shared-shift heuristic and the best of N random genomes
   are frozen before the search and reported on a scratch set. Neither decides the pass.
7. **Pilot.** It uses train and tuning data only, runs no search and must pass before the freeze. If the heuristic
   finds no headroom, the goals may change before the freeze, at most twice, and each change is logged here. After
   that the result is "the published numbers are already near the best for these goals". On 2026-12-23 the pilot cut
   the player's time from seven days to 2, with goals and weights unchanged, because on 120 train players (no tuning or
   promotion data) at the published numbers the median idler and planner had all 19 unlocks by 18% and 11% of their open
   time and the median clicker reached 17.5, while at 2 days the last unlock comes at 62% and 39% and the median clicker
   reaches 10.
8. **Template first.** The number-tuning manifest lists only card genes, so the setup is refused today (SP0066). A
   commit of its own, before the habitat, adds the kinds `worker` and `research` and the genes `cost_step`,
   `rate_step`, `price_step` and `reputation_step`: six lines of data and no engine code. It changes the template
   hash, so the golden files are written again. FF-12 then holds for the habitat, but D-17's aim does not yet: a new
   game still needs its gene names in the shipped manifest. Taking them from the setup file needs an RFC.
9. **Mutation.** With a range of 20, D-73 gives a step of 1 for any `mutate_pct` below 10. No `mutate_step_pct` is
   needed. *This was wrong: the first search stalled on steps of 1. D-90 replaces this item.*

Changes D-18 (days, not months), D-68 (the baseline and its hand pass) and RFC 0002 §10.
→ R-M1-06, D-17, D-18, D-35, D-68, D-73, AC-M1-25, AC-M1-38, FF-12.

**D-89 — The third card run keeps one population and takes 100 seasons.** Approved 2026-12-23.

1. **Measured reason.** The second run (D-87) kept each niche's elites by the score on that niche's own decks, which
   need not raise the overall score. Local searches on the same train set compared the settings. Each winner was then
   scored on 240 scratch decks:

   | Setting | Seasons | Train score | Scratch score |
   |---|---|---|---|
   | D-87, niches by play style, 20 children each | 25 | 0.026 | 0.014 |
   | the same with `mutate_pct = 4` | 25 | 0.020 | -0.037 |
   | no niches, 60 children | 25 | 0.109 | 0.067 |
   | no niches, 60 children, `mutate_pct = 4` | 25 | 0.105 | 0.050 |

   The third setting went on to 50 seasons and scored 0.194 on the train set. On 240 other scratch decks it scored
   0.103, where its winner at 25 seasons scored 0.039. The train score was still rising at the end.
2. **Setup.** `examples/cardgame_long.toml` is `examples/cardgame_wide.toml` with no `niches`, a population of 60 and
   100 seasons. Each season still has 60 children. The goals, weights, gate and sets are those of D-87.
3. **The test.** Without niches, the bootstrap draws from all decks together, not from each play style. The test rule,
   its confidence, the minimum gain and one test per set stay. The promotion set is still the unspent one of seed 4.
4. **Order of the run.** As in D-87 item 5: search in CI, score the winner on scratch decks of new seeds, then the
   owner decides on the promotion test.
5. **AC-M1-11** still runs a setup with niches: the second run did that. AC-M1-24 now asks for a pass with this setup.
→ AC-M1-11, AC-M1-24, D-35, D-60, D-85, D-86, D-87.

**D-90 — `mutate_step_pct` sets the size of a mutation (RFC 0006).** Approved 2026-12-23. Replaces D-88 item 9.

1. **Reason.** `mutate_pct` set both how often a gene changes and how far, so a search with rare changes had only tiny
   ones. The economy's first search stalled on that.
2. **Key.** `[breed]` takes an optional integer `mutate_step_pct` from 1 to 100: the largest step as a percent of the
   gene's range, in the `S` of D-73. Without it `S` uses `mutate_pct` as before. Nothing else in D-73 changes, and fresh
   and bred children use the same rule.
3. **Plan.** The compiler leaves the key out when it equals `mutate_pct`, so one meaning has one plan hash (R-LANG-07).
   A stored plan with a redundant or out-of-range key is refused. Plans without the key keep their hash. An engine from
   before this change reads the plan strictly, so it refuses a setup, plan, store or bundle with the key. No release is
   tagged yet, so the plan and fossil formats stay 1.

→ R-M1-04, R-LANG-04, R-ORG-06, D-73, D-88, AC-M1-11, AC-M1-16.

**D-91 — The card promotion set has 300 decks.** Approved 2026-12-23. Changes D-87 item 2 for the promotion set only.

1. **When this was decided.** After the third search (D-89) and after its winner was scored on scratch decks, and before
   any promotion deck of seed 4 was drawn. The choice uses scratch results only.
2. **Reason.** The winner scored 0.292 on the train set. On four scratch sets of 120 decks it scored 0.060, 0.116, 0.098
   and 0.114, with lower bounds of 0.007, 0.067, 0.038 and 0.052. So with 120 decks the draw of the decks decides the
   verdict. Only the baseline and one candidate play the set, so its size costs minutes.
3. **Set.** 100 decks for each play style, every pair played twice, once with each deck first: 89 700 cases. The stream,
   the refusals and the first seed (4) stay those of D-87. The train set and its hash stay.
4. **Why not more.** The first plan was 480 decks. A rehearsal of the whole test on a scratch set stopped with SP0082:
   `summarize` gets every case in one message, about 109 MiB there, and RFC 0002 allows 64 MiB. About 365 decks fit.
5. **Rehearsals with 300.** The judge runner, on a throwaway copy of the store and a scratch set of this generator, gave
   0.171 with a lower bound of 0.136. Three more scratch sets, scored outside the engine by the same formula, gave 0.126,
   0.122 and 0.134 with lower bounds of 0.090, 0.085 and 0.098.
6. **Unchanged.** The candidate, the setup, the test rule, its confidence, the minimum gain and one test per set.
→ AC-M1-24, D-35, D-60, D-87, D-89.

**D-92 — The economy's second freeze, with `mutate_step_pct = 100`.** Approved 2026-12-23.

1. **First search.** The run under the first freeze was stopped after 55 of 100 seasons, on train players only. Its best
   train score was 0.051 and had not risen since season 38. No promotion test ran, and the promotion set of seed 1 was
   never written, scored or read. RFC 0006 gives the cause: steps of 1.
2. **Change.** `examples/economy.toml` gets `mutate_step_pct = 100`, chosen by the short runs in RFC 0006 on train
   players and checked on tuning players. The goals, weights, gates, genes, baseline, population and seasons stay.
3. **New freeze.** A changed input needs a new freeze and a fresh run (RFC 0002 §10). The pilot runs again, and the new
   promotion set comes from seed 2. The set of seed 1 counts as spent (D-60).
4. **Seen before the freeze.** The short runs share train players with the search, and their winners scored 0.114 to
   0.229 on the tuning players. So the tuning set can no longer serve as an unseen check.
→ R-M1-06, D-60, D-68, D-88, D-90, AC-M1-25, AC-M1-38.

**D-93 — The third card run passes its promotion test.** Run once, 2026-12-24, with the maintainer's approval.

1. **Workers.** The 100-season search (D-89) gave the same elites, scores and organ states with one and with four
   workers on Ubuntu 24.04 x86_64. `inv_1_same_fossil_for_any_workers` covers the fossil's bytes on a small run. The full
   run made its fossil once, from the four-worker store.
2. **Result.** On the 300 decks of seed 4 (D-91) the winner scored 0.121 with a lower bound of 0.087, above the 0.05 that
   a pass needs. The verdict is "pass", and the set is spent (D-60). It changes 45 numbers of 35 cards, by 54 points
   in all. The fossil is `fossils/bot_matches-2db18f88….toml`.
3. **What it does not show.** The train score was 0.292, so well under half of the train gain carried over to unseen
   decks. The gain holds for these bots and this deck generator. It is measured against the published cards, not against
   another tuning method.
4. **Earlier tests.** This is the second promotion test of the engine on cards. The first, with another setup, was a
   "no" on the set of seed 3 (D-86). The second search was scored on scratch decks only.

→ AC-M1-24, D-60, D-86, D-87, D-89, D-91.

**D-94 — The economy passes its promotion test.** Run once, 2026-12-24, with the maintainer's approval.

1. **Result.** The search under the second freeze (D-92) ran its 100 seasons and scored 0.233 on the train players. On
   the 3 000 promotion players of seed 2 its winner scored 0.237 with a lower bound of 0.234, above the 0.05 that a pass
   needs. The verdict is "pass", and the set is spent (D-60). The fossil is `fossils/economy-5e721ae1….toml`.
2. **Comparison on the frozen scratch players** (`freeze.py compare`, 3 000 players; it does not decide the pass):

   | Genome | Score | Longest wait, share of the time | Unlocks missed | Numbers changed |
   |---|---|---|---|---|
   | Published numbers | 0 | 50.0% | 3.40 | 0 |
   | Heuristic, all worker costs up | 0.080 | 33.6% | 3.97 | 8 |
   | Best of 6 000 random genomes | -0.023 | 35.9% | 2.38 | 36 |
   | Sporo's winner | 0.234 | 26.2% | 2.96 | 10 |

   The random genomes are a weak rival. Each one changes nearly every number, and the goals charge for each change.
3. **What it does not show.** The gain is in Sporo's own goals for these simulated players (D-88 item 4). No other
   tuning method was compared. The best score did not rise after season 20, and all ten changed numbers are at an edge
   of their range.
4. **Still open in AC-M1-25: the path check (FF-12).** The habitat has no pull request of its own: it is part of the one
   for MVP 1. Its search also needed a general engine setting, `mutate_step_pct` (RFC 0006). The engine has no code for
   this game, but no check in CI proves that yet.

→ AC-M1-25, D-60, D-88, D-90, D-92, FF-12.

**D-95 — FF-12 checks the engine's words, not a pull request's paths.** Approved 2026-12-24. Closes D-94 item 4.

1. **Reason.** AC-M1-25 asked that the economy's pull request touch only its own files. The habitat has no pull request
   of its own, so that check could never run. It also says nothing about engine code that was shaped for a game earlier.
2. **Check.** `ff_12_engine_source_names_no_game` reads the names from the files: each folder and simulator in
   `habitats/`, their tags, tag values, measures and checks, and the template's table names. No Rust file under
   `engine/crates/*/src` may contain one, in code, text or comments. Files named `tests.rs`, `tests/` and `benches/` may.
   A new habitat is covered as soon as its simulator file exists. `ff_12_rejects_planted_names` shows that it can fail.
3. **Exceptions.** `fast`, `slow` and `worker` are ordinary engine words. `sporo-grow/src/lib.rs` may name the table
   `creatures`: the self-test of a template plants one item in it.
4. **What it does not show.** Gene names are not checked, since `cost` and the like are common words. A rule made for one
   game without naming it would pass. Review still has to catch that.

→ AC-M1-25, D-17, D-18, D-88, D-94, FF-12.

**D-96 — Setup language, Level 1.** Approved 2026-12-24 with RFC 0004.

1. **Grammar.** The language is the second form of the setup file, with the grammar of
   [RFC 0004](../../../rfc/0004-language-level-1.md). Both forms give the same value tree to one checker and one
   compiler, so the same meaning gives the same plan hash. TOML stays supported.
2. **Extension.** A file whose resolved name ends in `.sporo` is in the language; every other file is TOML.
3. **New error codes.** SP0102 bad text, SP0103 bad line, SP0104 repeated, SP0105 wrong form. No code changed.
4. **Sample message.** The RFC's second sample names a shipped check. FF-12 forbids that in engine source, so the
   message is `keep is not a must form. Example: must check my_check.`
5. **Line numbers.** `Line N:` is not part of a message. The CLI prints `<file>:<line>: <code> <message>`, and learner
   mode will say the line from the same number.
6. **No genes.** A `seed` part without a `gene` line gives SP0034, as an empty `genes` list does.

→ R-LANG-04, R-LANG-06, R-LANG-07, R-LANG-08, AC-M1-26, D-14, D-38.

**D-97 — Stage A: no pairing rule goes to an RFC, and what the result covers.** Approved 2026-12-24.

1. **Result.** On cards (D-89 setup, 25 seasons, 12 project seeds for each variant, 300 scratch decks), "all elites
   are parents", "30 cells" and "a far partner" changed the unseen score by +0.003, +0.002 and +0.004 against 0.084.
   The 95% intervals end at +0.023 to +0.025. None met the rule fixed beforehand: a gain of at least 0.02 at 5% after
   Holm.
2. **Decision.** No `partner` key and no key for the number of cells is added on this evidence. `parents_top_pct =
   100` stays possible. Today's draws and plan hashes are unchanged.
3. **Scope.** The test could show a gain of about 0.035 or more. It covers three rules that draw parents evenly from
   the archive, one game, 25 seasons, and searches that were all still improving. It is not a finding that the parent
   pool or pairing has no effect.
4. **Spent.** Scratch seeds 10^9 + 51 to 55 are spent for choosing pairing settings.

→ R-M1-04, D-51, D-73, D-89.

**D-98 — The stated case count is checked against the train set.** Decided 2026-12-24 at the MVP 1 gate.

1. **Rule.** `sporo run`, and `habitat check` without `--cases`, count the train inputs in the store. A number other
   than the setup's `cases_per_season` (or `matches_per_season`) is refused with the new code SP0106, which names both
   numbers. Nothing is written first, so a partial import cannot pass for a full one.
2. **Stored runs.** There is no exception for a run already in the store, open, finished or claimed. A corrected number
   gives another plan hash and so another run.
3. **Not affected.** `why`, `diff`, `debug`, replay, `plan check` and `habitat check --cases` do not compare the count.
   A fixture file is a deliberate sample.
4. **Expired rows.** `sporo run` leaves expired train rows out of the count and `habitat check` counts them. No import
   sets an end date today, so the two agree.

→ R-LANG-04, D-49, D-65, D-87.

**D-99 — A promotion set too large for a request is refused before the claim.** Decided 2026-12-24 at the MVP 1 gate.

1. **Rule.** For an unclaimed set, the judge runner builds every `simulate` request of the test and the `summarize`
   request, with `0` as each result. If one is over the 64 MiB of RFC 0002, the runner refuses the set (SP0079). This
   happens before the first season and again before the claim. The code that sends the requests builds them, and the
   reply stays a category.
2. **A lower bound.** `0` is the shortest result, so a set that fits is never refused. Real results are longer, so a set
   near the limit can still fail after the claim, and so can one that needs more than `call_ms` in `summarize`. A
   rehearsal of the whole test on a scratch set of the same size stays required (D-91).
3. **Ways out.** An oversized fresh set stops every new search in its project, and more rows cannot help. Use a new
   store with a smaller set. If only `summarize` is too large, a shorter `summarize_input` also works.
4. **Claimed sets.** The size check never refuses a claimed set. Its test runs again under the same key (D-79).

→ R-M1-03, AC-M1-15, D-79, D-91, RFC 0002.

**D-100 — Fuel is the only stop for a body in MVP 1.** Decided 2026-12-24 at the MVP 1 gate.

The engine sets an epoch deadline on every guest call and classifies an interrupt as an infra error (R-DET-06), but no
command starts the timer. Fuel bounds every guest instruction, and the number-tuning template's host calls do bounded
work. The timer is started when a template can make a host call without a bound.

→ R-DET-06, AC-M1-08.

## 2. Questions and how they were settled

Q-21 is open. A new question gets the next free number.

| ID | Question | Settled by |
|---|---|---|
| **Q-1** | The card game itself: its rules, bots, decks, what `plan` takes and returns, and the baseline numbers. | D-30 (LOCM 1.2, its published values), D-36 (sizes) |
| **Q-2** | What `decks_played` measures without real players, and how it stays a different measure from `distance_from_50pct_win_rate`. | D-31 |
| **Q-3** | The exact math for `grow`, `field` and `trail`. | D-37 |
| **Q-4** | The full grammar of the setup language. | D-38 |
| **Q-5** | Each new kind of problem needs a body template written once. How small can a template be? | D-39, D-17 |
| **Q-6** | Prompt injection: planted text in real data can push the AI toward bad code. | D-41 (a risk, §4) |
| **Q-7** | How to recover a lost owner key, and who may enroll devices for `herd`. | D-42 |
| **Q-8** | Data deletion rules per country; needs legal advice. | D-43 (a default; legal check before real users) |
| **Q-9** | Whether componentize-py builds are reproducible. | D-44 (a default; a test before Python candidates) |
| **Q-10** | The promotion test: the test, the confidence, the minimum gain, the set size, the paired unit, several niches and repeated runs. | D-35 |
| **Q-11** | Whether the nature word or the plain word comes first in learner mode. | D-45 |
| **Q-12** | Real sizes for jobs and workers, until measured. | D-40, D-85 (measured) |
| **Q-13** | 20 programs over a few nights is a small search. Sporo may never beat OR-Tools on routing. | D-46 |
| **Q-14** | Web domains and a legal trademark check for the name. | D-47 (a check before the first release) |
| **Q-15** | What a niche holds in MVP 0, what a pyribs archive per niche is, and whether one fossil or one per niche is proposed. | D-33 |
| **Q-16** | The scoring formula: how `less` and `more` lines combine, a baseline value of zero, and how a `must` line is checked. | D-32 |
| **Q-17** | The search's details: the first population, fresh children, "top 20%", the mutation, the season count, the seed encodings and the generator. | D-34 (MVP 0), D-58 and D-62 (engine) |
| **Q-18** | Where the simulator runs, in which languages, and whether a template is needed for number tuning. | D-17 (the number-tuning template) and D-29 (the owner's process, any language, one protocol) |
| **Q-19** | MVP 1's second test habitat. | D-18 (a game economy) |
| **Q-20** | Whether `niches` is in MVP 1. | D-19 (the archive in MVP 1) |
| **Q-21** | Whether `sporo0 run` writes a static HTML report before the dashboard (`delivery/62` Later). | open |

### 2.1 Options weighed for the MVP 0 blockers (kept for the reasoning)

These were the options. The choices are D-30 (Q-1), D-31 (Q-2) and D-35 (Q-10). For Q-1 none of the three rows was
taken as written: the third (an existing open card game) came closest, with LOCM answering its two objections, since
the card list is MIT-licensed and the battle rules are small.

**Q-1, the baseline.** The test means nothing if the baseline is weak, and the person who builds the search also
tunes the baseline.

| Option | For | Against |
|---|---|---|
| Hand-tune the numbers before the search exists, with a stated time limit, then freeze the file | honest: the tuner cannot know what the search will find | the game is new, so nobody has real skill at it |
| Start from balanced numbers and break a few cards on purpose | the true answer is known, so a win is easy to check | it tests repair of a known fault, not "beat a human" |
| Take the rules and numbers of an existing open card game | a real human baseline | licence, and far more rules than a small simulator needs |

Also weighed under Q-1: the cost of the simulator, which sets how many seasons a run can afford (D-36).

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
- **A "no" is a result.** MVP 0 asks whether the search can win. What is recorded and what happens next if the search
  loses is in D-35.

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

**Q-21, a run report before the dashboard.** Proposed: `sporo0 run` writes one static HTML file at the end of a
run, with no server: each niche's archive as a heatmap, the best score per season against the baseline, and win rates
per play style, all from train data only (INV-2). It would be a small slice after MVP0.7. Against: it is work outside
the MVP 0 exit, and the web dashboard (`delivery/62` Later) may replace it.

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
| **The LOCM card list's license:** the vendored list is MIT-licensed, but no statement covers the card names and texts on their own. | vendored only from an MIT-licensed copy, with its copyright notice and a citation of the paper (D-30, R-M0-14); the genes touch only numbers; if the authors object, the names and texts can be replaced by ids without changing a result. |
| **The published values were tuned for another game:** LOCM is balanced for a draft and for many kinds of player, not for three fixed-deck styles played by two bots. | the claim is kept small: a win shows the search beats the published values in this habitat, on decks it never saw, not that LOCM is badly balanced (P-4, P-7). |
| **`sporo0`'s LOCM engine may differ from the real game.** | a parity test against `gym-locm` (R-M0-15); the baseline and every candidate go through the same engine, so the comparison stays fair even where a rule differs. |
| **The parity test depends on a package Sporo does not control:** `gym-locm` may stop installing on a new Python. | it is a developer-only check on one pinned Python version, never needed at run time (D-30). |
| **Promotion decks are not independent:** they share matches, so the bootstrap may be too sure. | the test of the test over many seeds (AC-M0-20); one test per promotion set (D-35). |
| **Prompt injection:** planted text in real data can push the AI toward bad code. | redaction, made-up examples, no promotion data in prompts, the build sandbox, the owner's yes (D-41); never fully solved. |
