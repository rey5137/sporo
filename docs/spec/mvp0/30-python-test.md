# 30 — MVP 0: the Python Test

**Covers:** what MVP 0 builds, its folder layout, its setup file, its nine steps as rules, the MVP 0 form of the
general rules, and the acceptance criteria each step must meet.
**Read when:** working on anything under `mvp0/`.
**Owns:** `R-M0-*`, `AC-M0-*`. Slices are in `docs/plan/mvp-plan.md` §1.

---

## 1. The question

MVP 0 is a small Python test. It answers one question before any time goes into the Rust engine: can the search beat a
human on a real problem? The problem is card-game balance (`concept/13` §2). The game is Legends of Code and Magic
(LOCM) 1.2, and the baseline is its published card values, tuned by its designers (P-3, D-13, D-30).

The problem is the first audience's own (`SPEC.md` §0): a designer who tunes card numbers by hand. MVP 0 does not serve
that designer yet, because the game is built in. Its simulator is the first example of the habitat contract
(`concept/10` §6), which adds no rule to MVP 0.

In MVP 0 the body is a plain Python function `plan(input, genes) -> output` (D-55), the niche archive is
pyribs, the setup file is TOML (`concept/12` §3), and a fossil is a TOML file in git. There is no sandbox, no AI, no
database and no organ beyond `thrive`, `breed` and `niches` (P-2).

## 2. Layout

**R-M0-01** `MVP0` The package lives under `mvp0/`:

```
mvp0/
  pyproject.toml         # Python 3.12+, pyribs, tomli-w; exact versions pinned
  sporo0/
    config.py            # reads the TOML setup file
    streams.py           # seeds, stream keys and the generator (R-M0-16)
    sim.py               # the habitat: LOCM 1.2 bot matches with a fixed seed
    body.py              # plan(input, genes) for card-game balance
    judge.py             # gates, scores against the baseline, paired test
    search.py            # seasons, breed, mutate, pyribs archive per niche
    fossil.py            # writes and reads fossil TOML files
    cli.py               # sporo0 run | why | diff
    locm/                # the vendored LOCM card list and its license (R-M0-14)
  examples/
    cardgame.toml        # the setup file
    baseline_cards.toml  # the published creature values
  data/
    train/               # inputs the search may use
    promotion/           # inputs used only to decide a fossil
  fossils/               # one TOML file per fossil, kept in git
    promotion_tests.toml # the log of every promotion test (R-M0-17)
  runs/                  # scratch runs, ignored by git
  tests/
```

The input generator and the two loaders of step 2 get their own module under `sporo0/`, named when that slice is
planned. `pyribs` and `numpy` are pinned to exact versions, because a fossil must be the same bytes on every runner
(R-QA-08).

## 3. Steps

**R-M0-02** `MVP0` **Setup file.** `config.py` reads the setup file it is given (`examples/cardgame.toml`) into frozen
dataclasses. It accepts only the tables and keys of `concept/12` §3. An unknown table or key, a missing key or a value
of the wrong type is refused with an error naming the table and the key (R-LANG-04).
Check the published baseline values and the finite weight total before simulation (R-M0-05, D-54).
Search needs `thrive.population` in 3..2^32 and `run.seasons` in 1..2^32, including command-line overrides.
Both upper bounds are inclusive because the numbers encoded as `u32be` start at zero (R-M0-16).
Require `run.mode = "fast"` and `niches.by = "play_style"`. In `breed`, require `parents_top_pct` in 1..100,
`mutate_pct` in 0..100 and `mix_from_parents = 2`. Each gene needs at least two values. At least one
`cards_changed_at_most` gate must limit survivors to at most 40 changed creatures (R-M0-06, D-51).

**R-M0-03** `MVP0` **Step 1, simulator.** The game is the battle phase of Legends of Code and Magic (LOCM) 1.2
(D-30, D-48). There is no draft phase. `body.plan(input, genes)` runs once per candidate. It takes the published
card list and the candidate's 116 triples in creature id order (D-55). It returns the list with all 348 genes
applied (cost, attack and defense). Items are unchanged.
`play_match(cards, deck_a, deck_b, first, match_seed)` takes that tuned list, two decks, which deck plays first
and a match seed. It returns `(winner, turns)`. The seed only shuffles the decks (R-M0-16).

| Battle | Rule |
|---|---|
| Start | Each player starts with 30 health and 30 cards. Deal 4 to the first player and 5 to the second before ordinary draws. Their first actions start with hands of 5 and 6 respectively. |
| Mana | Base mana grows by one per turn from 1 to 12. The second player gets 1 extra each turn (up to 13 total) until ending a turn with no mana left. |
| Board | Each player has two lanes of three creatures each. Attacks stay in one lane. An opposing Guard in that lane must be attacked before other targets there or the opponent. |
| Abilities | Charge allows an immediate attack. Ward absorbs positive damage once. Lethal requires positive damage. Breakthrough deals excess attack damage to the opponent. Drain heals the attacking player for damage dealt, including overkill. |
| Items | Green targets a friendly creature, red an enemy creature, blue an enemy creature or the opponent. Items reach either lane. Apply printed health changes and extra draws independently. |
| Runes | Crossing 25, 20, 15, 10 or 5 health on the way down grants one extra draw next turn per rune broken. Healing never restores a rune. |
| Draws | Draw one card plus any extra draws at the start of a turn. Each unavailable draw drops health to the next remaining rune and breaks it, or to zero if none remain. Check for an empty deck first. Otherwise a full hand of eight wastes the draw without taking a card. |
| Rounds | `turns` starts at 1 and increases after the second player passes. From round 51 on, treat the active player's deck as empty before drawing. |
| Simultaneous lethal damage | If both players die together, the second player wins, as in `gym-locm` (D-48). |

A deck is a list of 30 card ids, at most two of one card, tagged with a play style, which is the niche. The style is
set from the published card values, never from a candidate's, so a deck is the same deck for every candidate:

| Play style | The deck holds | Bot |
|---|---|---|
| `fast` | only creatures, at least 22 of them with a published cost of 3 or less | max-attack |
| `slow` | at least 14 cards with a published cost of 5 or more, at least 6 creatures with Guard, at least 4 red or blue items | rule-based |
| `combo` | exactly 10 green items and 20 creatures, at least 10 creature copies with Lethal, Ward or Drain (count each copy once) | rule-based |

The two bots are deterministic ports of the battle agents in `gym-locm` (D-48). Each chooses one action, then
considers the new state, and passes when out of actions. Neither draws random numbers. Each card copy has a unique
instance id. Both bots keep hand order, scan the left lane before the right and keep summon order within a lane.
Equal attacks keep their original order. No set or dictionary order decides an action.

- **Max-attack** takes the highest-attack eligible attacker in the first lane with one. It attacks the first
  opposing Guard there, or the opponent if there is none. If it cannot attack, it summons the highest-attack
  affordable creature into the first lane with room. It ignores items.
- **Rule-based** takes the first affordable play it can make in hand order. It summons only into lane `turn % 2`
  (right on odd rounds), plays green on the first friendly creature, red on the first enemy creature and blue on
  the opponent. If it cannot play a card, it attacks in board order, targeting the first opposing Guard in the
  attacker's lane or the opponent. It checks `can_attack` directly, so it skips newly summoned Charge creatures.

**R-M0-04** `MVP0` **Step 2, inputs.** Sets of decks and match pairings are generated from fixed seeds, one seed for
each set. Train uses 1 and promotion starts at 2, increasing by one per fresh attempt (R-M0-17). Each set lives
in `data/<set>/decks.toml` and `data/<set>/pairings.toml` (D-49).
The train set has 30 decks, 10 for each play style; every pair of decks plays 8 matches, 4 with each deck
first: 435 pairs, 3 480 matches, which is `matches_per_season`. The promotion set has 60 decks, 20 for each play style;
every pair plays 6 matches, 3 with each deck first: 1 770 pairs, 10 620 matches (D-35, D-36). The two sets share no
deck and no pairing. The search's loader can open only `train`, and no module the search imports reads `promotion`
(INV-2).

Before baseline simulation or search, the train loader compares the D-49 hash of both files' raw bytes with the
pinned seed-1 hash in `inputs.TRAIN_SET_HASH`. Only a match permits parsing either file. A mismatch names the
observed hash and directs the user to regenerate with `uv run sporo0 inputs`, even for malformed TOML.
Loading never regenerates the set.

The train loader, setup and baseline readers, train cache reader and fossil readers (including comparison with an
existing fossil at publication) check the opened file before reading bytes from that same descriptor. They refuse
regular files with multiple hard links, even local copies, and files whose device and inode match a file under
`data/promotion/`. The check inspects directory entries and file metadata only. A missing promotion directory is
allowed. A permission error inspecting it stops the read.

**R-M0-10** `MVP0` **One seed per match.** The baseline and every candidate use the same match seed and seats saved
with each pairing in the input file. Only the deck shuffles use that seed (D-48, R-M0-16). The baseline can be
scored once (R-M0-05), an elite's score does not change from season to season, and the paired test compares like
with like (R-M0-07). The season seed feeds the search only, never the simulator.

**R-M0-05** `MVP0` **Steps 3 and 4, baseline and judge.** The baseline (the published creature values) is scored once
per set and saved separately (D-50). After checking types and ranges, compare each creature's cost, attack and
defense with the packaged card list in id order. Refuse the first difference naming
`thrive.baseline.creatures.<id>.<gene>`. Equivalent TOML formatting is accepted.

The search uses only train. Only the promotion test computes or reads the promotion baseline. The judge checks
the `must` lines before planning. A candidate that fails one is out, never scored
low (INV-3). A `must` line is a named check with parameters (`concept/12` R-LANG-08). `cards_changed_at_most` fails a
candidate when more than `value` cards differ from the baseline in any gene. The baseline must pass every `must` line,
or the run is refused with the check's name. Planning is also a gate (R-M0-12, D-55).

The measures, each over the decks of one set (D-31, D-32):

- `distance_from_50pct_win_rate`: the mean over decks of `|win_rate - 0.5|`. A deck's win rate is its wins divided by
  its matches, both whole numbers.
- `changes_from_current_cards`: the sum over creatures of `|cost change| + |attack change| + |defense change|` from
  the baseline. It is one number for a candidate, and zero for the baseline.
- `decks_played`: with `w = max(0, win_rate - 0.40)^2` for each deck, `(sum of w)^2 / (sum of w^2)`.

The score (R-SEA-06, D-32): for each `thrive` line, `n = value / baseline value`; where the baseline's value is zero,
`n = 1 + value / scale`. Only a zero baseline takes a `scale` (R-LANG-09). Every weight is a positive integer.
The gain is `1 - n` for a `less` line and `n - 1` for a `more` line.
`score = sum(weight * gain) / sum(weight)`. The baseline scores 0, and higher is better. All of it is plain Python
float arithmetic with `+ - * /` only. Sum in a fixed order (decks by id, creatures by id, all `less` lines in file
order then all `more` lines in file order). Use no `numpy` sum or `math` function that may differ between machines
(R-QA-08). At setup and in `score()`, accumulate weights from `0.0` with `+= float(weight)` in that same line order.
Refuse conversion overflow or a nonfinite running total naming the first offending `weight` key (D-54).

**R-M0-06** `MVP0` **Steps 5 and 6, search and fast mode.** Fast mode runs `[run] seasons` seasons back-to-back on the
train data; `sporo0 run` starts it. D-51 fixes draw order on the streams of R-M0-16 (D-33, D-34).

- **A candidate** is one full set of creature numbers. Evaluate each distinct genome that passes the gates exactly
  once over every match in the train schedule. Use those same match results for the overall score and all niche
  scores (D-33). One memo by genome hash starts with the baseline and keeps train results, scores and rejections
  across all niches and seasons (INV-8). Keep ancestry separately. A failed gate consumes the slot without play,
  score, retry or archive offer.
- **A niche** is one play style. Its score is the score of R-M0-05 with `distance_from_50pct_win_rate` taken over the
  decks tagged with that style for both candidate and baseline. Count all their matches, including those against other
  styles (D-50). Refuse a distance line whose baseline is zero in only one of the two scopes, naming the line and style.
  The other lines cover the whole train set. The overall score takes the distance over all decks.
- **One pyribs `GridArchive` per niche,** with one measure, the number of cards changed from the baseline (0 to 40),
  in 10 cells: `cell = min(cards_changed // 4, 9)`. A candidate takes a cell if the cell is empty, if its niche score
  is higher, or if the scores are equal and its genome hash is smaller. pyribs only stores: no emitter and no pyribs
  sampling is used. A child is offered only to the archive of its own niche. Count each changed creature once.
  Resolve winners before clearing and refilling in cell order. Identical genes keep the incumbent or earliest birth.
- **`population`** is the number of children for each niche in each season (20 by default). Freeze every niche's
  parents before birth. Visit combo, fast, slow in order, children numbered from zero within each niche.
- **Season 0:** child 0 is the baseline with no parents or draws. All others are fresh mutations of the baseline.
- **Later seasons:** breed all but the last two children. Those two are fresh (R-SEA-03). Fresh children name the
  baseline as parent and use only the `fresh` stream. Bred children use `parents`, `mix` and `mutate` separately.
- **Parents:** the niche's elites at the start of the season, ordered by niche score from the highest, then by genome
  hash from the smallest. The first `ceil(parents_top_pct% of the elites)`, and at least 2, may be parents. Two
  different parents are drawn evenly from them; if the archive holds one elite, it is both.
  Record both in draw order. D-51 specifies the draws for each pool size.
- **Mixing:** for each creature in id order, `below(2)` picks parent zero or one for the triple, even for equal genes.
- **Mutation:** for each gene (creatures in id order; cost, attack, defense), a change happens with a chance of
  `mutate_pct` in 100. Each successful `below(100)` draw immediately consumes `below(2)`, zero for down and one for up.
  Reflect an outward step without a redraw. If unchanged, draw `below(348)` and then the direction.
- **The proposal:** after the last season, the elite with the highest overall score over all three archives, ties to
  the smaller genome hash, is the run's one candidate for the promotion test. For identical retained genomes use the
  earliest birth by season, niche order and child number, keeping its original season seed (D-51).

**R-M0-07** `MVP0` **Step 7, promotion test.** The test is a paired bootstrap over promotion decks (D-35, R-SEA-09).
The baseline and the run's one candidate (R-M0-06) play every promotion match, so each deck has two win rates. Then,
10 000 times: for each play style in name order, draw as many decks as the style has, with replacement, from the
promotion stream (R-M0-16); on the drawn decks compute every `thrive` line for both sides and the candidate's score
(R-M0-05), dividing by the drawn baseline's values. `changes_from_current_cards` is the candidate's one number in
every draw. Sort the 10 000 scores from the lowest. The candidate passes if the score at index 500, counted from 0, is
above the minimum gain, 0.05. That is 95% confidence, one-sided. The resample count, the index and the minimum gain
are fixed in `judge.py`, not in the setup file, and are written to the log and the fossil.

**R-M0-11** `MVP0` **The promotion set is used once.** The promotion test runs after the last season of a
`sporo0 run`, never during the search, and nothing it reads or returns reaches a later season (INV-2, D-4). Any random
choice the test makes comes from a stream made from the project seed (R-DET-02). A promotion set is tested once in its
life: a second test of the same set is refused unless it is the same run again (R-M0-17).

**R-M0-08** `MVP0` **Step 8, fossil.** On a pass, write `fossils/<name>.toml`: the format version `format = 1` as the first key (RFC 0001), genes, scores, baseline scores, the
promotion test's result and settings, project seed, the season count, the season number and season seed of the
winner's birth, the niche it was born in, parents, the SHA-256 of the setup file, of the baseline file, of the card
list and of each input set (R-DET-01), and the versions of `sporo0` and its libraries. The file is written in a fixed
key order so the same fossil is the same bytes. The name and the content come only from those values: no date, time,
host name, path or worker count (INV-1). `sporo0` writes the file; a person commits it (R-REL-07).
Use the D-53 id as the filename stem and refuse conflicting bytes or a noncanonical or invalid fossil.
Replay requires matching inputs and a passing log row, reproduces train and promotion scores exactly and refuses
any mismatch without recording an attempt (D-53).

**R-M0-09** `MVP0` **Step 9, `why` and `diff`.** `sporo0 why` shows which genes changed from the parents and from the
baseline. `sporo0 diff` shows how win rates and scores changed between two fossils.

**R-M0-13** `MVP0` **Matches run in parallel, and the worker count changes nothing.** `sporo0 run --workers <n>` spreads
matches over `n` worker processes (default: the machine's core count). A worker gets the tuned card list and a slice
of pairings, and returns one result for each pairing; it keeps no state from one match to the next (R-M0-10). Results
are joined in the order of the input file, and wins are counted as whole numbers. Archives, saved scores, the log and
the fossil are the same bytes for any worker count, and no file records the count (INV-1, D-36).

**R-M0-14** `MVP0` **The card list is vendored with its license.** `sporo0/locm/` holds the LOCM 1.2 card list
(`cardlist.txt`, 160 cards, unchanged), the MIT license of the copy it came from with its copyright notice, and a
short source note: the repository and commit it was taken from, and the citation of the LOCM paper. The list comes
only from an MIT-licensed copy (the authors' `acatai/Strategy-Card-Game-AI-Competition`, or `gym-locm`), never from
`CodinGame/LegendsOfCodeAndMagic`, which has no license (D-30). The repo's `NOTICE` file names the list and its
license, and the package ships the three files. `examples/baseline_cards.toml` holds the published cost, attack and
defense of the 116 creatures, written from the list. This is part of the first slice (`docs/plan/mvp-plan.md` §1).

**R-M0-15** `MVP0` **`sporo0` has its own battle engine, checked against `gym-locm`.** `sim.py` implements the game and
the two bots itself (D-30). Only `tests/test_parity.py` imports `gym-locm==2.0.0b1`, an optional test dependency
in the `parity` extra. The Linux Python 3.12 parity job installs that extra and fails if a dependency is missing
or parity is skipped. Elsewhere the test may skip if the extra is absent.

The test plays a stated list of matches with the same draw order, bots and first player in both engines (D-48).
An internal entry point in `sim.py` plays without shuffling and returns the winner, turns and both final healths.
The public match result stays as in R-M0-03. The test adapts the reference engine as follows.

1. Make reference cards from the vendored list (the wheel omits it). Suppress `DraftPhase.prepare` while constructing
   `State(seed=0, version="1.2")`.
2. Give `players[0]` the deck that plays first and `players[1]` the other, both in forward draw order.
3. Set `state.phase = Phase.BATTLE` and `state._phase = state.battle_phase`. Give the battle phase a generator
   whose `shuffle` does nothing. Call its `prepare()` once. It reverses the decks and assigns instance ids.
4. Run the reference agents on that engine without cloning. Run the independent ports on `sporo0`. Map both
   results back to deck identities and compare the winner, round count and each deck's final health.
5. Check that each ability and each item colour actually takes effect. Exercise both bots, opening draws, bonus
   mana, empty decks, equal attacks and simultaneous lethal damage.

**R-M0-16** `MVP0` **Seeds, streams and the generator** (R-DET-02, D-34). Every key is SHA-256 over a tag (ASCII, ending
in one zero byte) followed by fixed-width fields. `u32be` and `u64be` are unsigned big-endian integers; a name is one
length byte followed by its UTF-8 bytes. The project seed is a whole number from 0 to 2^64 - 1.

| Key | Bytes hashed |
|---|---|
| season seed | `"sporo0/season/v1\0"`, `u64be(project_seed)`, `u32be(season_no)` |
| stream key | `"sporo0/stream/v1\0"`, season seed (32 bytes), name(purpose), name(niche), `u32be(child_no)` |
| inputs key | `"sporo0/inputs/v1\0"`, name(set), `u64be(set_seed)` |
| match key | `"sporo0/match/v1\0"`, `u64be(match_seed)` |
| promotion key | `"sporo0/promotion/v1\0"`, `u64be(project_seed)` |
| genome hash | `"sporo0/genome/v1\0"`, then for each creature in id order: cost, attack, defense, one byte each (348 bytes) |

D-49 fixes the set names, draw order and canonical input files for the inputs key.

The purposes are `fresh`, `parents`, `mix` and `mutate`. A stream is made from a key: block `i`, counted from 0, is
SHA-256 of the key followed by `u64be(i)`, and gives four `u64be` numbers in order. `below(n)` draws a number `x` and
draws again while `x >= 2^64 - (2^64 mod n)`, then returns `x mod n`. A shuffle is Fisher–Yates from the last place
down, with `j = below(i + 1)`. The generator gives no floats. Python's `random` and `numpy.random` are never used,
because they do not promise the same numbers on every version (R-QA-08).

A match copies its decks and uses one stream from the match key to shuffle A then B in stored pairing order
(D-48). For each deck swap positions `i` and `below(i + 1)` for `i` from 29 down to 1. Never call `below(1)`.
Continue with the next number for B, keeping any unused numbers in the current block. Draw from index zero first.
The first-player field assigns seats independently of the shuffle.

**R-M0-17** `MVP0` **The promotion log, and a "no".** `fossils/promotion_tests.toml` has one row for every promotion
test, in order: the SHA-256 of the promotion set, the train set, the setup file, the baseline file and the card list,
the search `run_id` (D-52), the project seed, the season count, the candidate's genome hash, the test's settings,
the score at the tested index, the score on the whole set (each deck once), and the verdict. Floats are quoted
`float.hex()` strings. A zero denominator on either side stops the test immediately, without another draw. Check the
whole-set score and every draw score for finiteness before sorting. A zero denominator or any nonfinite score gives
the verdict `undefined`. Record each unavailable or nonfinite score as `"undefined"`. The failure consumes the set.
If the proposal raises `PlanError`, refuse it before bootstrap. Write no row and leave the set available (D-55).
The log holds no date, and only totals leave the promotion set (INV-2). Before a test, `sporo0 run` regenerates the
promotion set in memory from its declared seed and refuses a byte mismatch. Every set validation error, including a
parse or train exclusion error, names the SHA-256 of the two files as read (D-49). If the promotion set already has a
log row, the run must match every known field before testing and reproduce the same row on replay. A mismatch at
either step causes `sporo0 run` to refuse the attempt and name the set. A new
attempt needs a newly generated promotion set. On a fail the row is written, no fossil is written, and the command
says so. After three failed attempts that changed only `seasons` or `population`, the answer is recorded as a decision
and MVP 0 ends with a "no" (D-35). Tests use small fixture sets and their own log, never the real ones.

## 4. Acceptance criteria

| ID | Step | Criterion |
|---|---|---|
| **AC-M0-01** | 1 | The same seed gives the same win rates twice; different seeds give different win rates. |
| **AC-M0-02** | 1 | A deliberately strengthened card raises the win rate of decks holding it above baseline by more than a stated threshold. Pair matches by seed and seat. State the seed, match count and why chance alone is unlikely to clear the threshold (R-QA-04). |
| **AC-M0-03** | setup | `examples/cardgame.toml` round-trips into the dataclasses. Refuse an unknown table or key, a missing key, a wrong type, a missing baseline, an edited creature value or an overflowing weight total, naming the table and key. |
| **AC-M0-04** | 2 | Regenerating the inputs with the same seed gives byte-identical files and the pinned train hash (`test_ac_m0_04_regenerate`). |
| **AC-M0-05** | 2 | The train loader refuses promotion paths and symlink aliases (`test_ac_m0_05_train_refuses_promotion`). Guarded reads refuse hard links and promotion file identities before reading bytes, including through directory symlinks with cycles (`test_ac_m0_05_hard_link`, `test_ac_m0_05_file_identity`, `test_ac_m0_05_directory_alias`). The scan checks names in sorted order and stops on denied metadata access (`test_ac_m0_05_scan_order`, `test_ac_m0_05_unreadable_metadata`). Refusing a setup directory closes its descriptor (`test_ac_m0_05_setup_directory_closed`). |
| **AC-M0-06** | 3, 4 | The baseline's `n` is exactly 1.0 for every `thrive` line and its score is exactly 0, including a line with a zero baseline value. Refuse a zero baseline value without a `scale` and a nonfinite weight denominator (D-54). Saved baseline scores reload equal. |
| **AC-M0-07** | 4 | Drop a candidate failing a `must` line or raising `PlanError` before ranking. Memoize the rejection and consume the child slot. Refuse a baseline planning failure even with a warm cache (D-55). |
| **AC-M0-08** | 5 | Two runs with the same seed, in two separate processes with different `PYTHONHASHSEED` values, give identical archives after N seasons. |
| **AC-M0-09** | 5 | Changing one niche's stream does not change another niche's children. |
| **AC-M0-10** | 6 | Fast mode ends a short run with a best train score strictly better than the baseline's; the test states its seed and season count (R-QA-04). |
| **AC-M0-11** | 7 | A known-better candidate passes; the baseline against itself fails; a gain under the minimum fails. |
| **AC-M0-12** | 8 | A fossil written then read is equal; a fossil replays to the same scores from its genes and the inputs its hashes name; a changed input file is refused; a fossil with a missing or unknown `format` is refused, naming it; the file holds no date, time, host name or path. |
| **AC-M0-13** | 9 | `why` and `diff` give the expected output on two fixture fossils. |
| **AC-M0-14** | exit | A fossil from `sporo0 run` beats the published card values on the promotion set with the paired test, and a second run with the same seed makes the same fossil, byte for byte. If the test fails, the exit is the recorded "no" of R-M0-17: the same log row from a second run with the same seed, and no fossil. |
| **AC-M0-15** | 2 | No deck, pairing or match seed appears in both committed sets (`test_ac_m0_15_disjoint_inputs`). Substituting a promotion deck or match seed in train is refused before simulation (`test_ac_m0_15_spliced_train`). A hash mismatch reports the observed digest and regeneration command before parsing, even for deeply nested arrays in either file (`test_ac_m0_15_hash_before_parse`). |
| **AC-M0-16** | 5 | Guarded train reads work without `data/promotion/` (`test_ac_m0_16_train_alone`). Search produces identical archives with that directory present or absent (`test_ac_m0_16_no_promotion`). The search process and its spawned simulation workers neither open promotion files nor import `sporo0.promotion` (`test_ac_m0_16_search_access`). The audit detects a promotion read made only by a worker (`test_ac_m0_16_worker_audit`). |
| **AC-M0-17** | 1, 5 | A run with 1 worker and a run with 4 workers give byte-identical archives, saved scores and fossil. Include a passing case that plays real baseline and candidate promotion matches and publishes both fossils independently (R-M0-13). |
| **AC-M0-18** | 1 | The Linux Python 3.12 job runs and passes R-M0-15 against `gym-locm==2.0.0b1`. Every listed match agrees on winner, turns and both final healths. The test proves each ability and item colour takes effect and includes a simultaneous lethal win for the second player. |
| **AC-M0-19** | 1 | The vendored card list has 160 cards and its license and source note beside it; `examples/baseline_cards.toml` equals the list's creature values; every baseline value is inside its gene's range (R-M0-14). |
| **AC-M0-20** | 7 | A candidate as strong as the baseline (the baseline's own numbers played on other match seeds), tested with a minimum gain of 0, passes on at most 18 of 200 input seeds. Use precomputed integer records for project seed 42 and input seeds 2–201, 18 decks (6 per style), every pair twice with reversed seats (306 matches per side). Report the count, seeds and set size and check fixture replay (R-QA-04). |
| **AC-M0-21** | 1, 5 | Fixed vectors for the season seed, a stream key, the first numbers of a stream, `below` and a shuffle agree on Python 3.12 and 3.13 (R-M0-16). With match seed 42 and both decks in id order 1 through 30, the first six draws are `19, 9, 24, 16, 25, 14` for A and `21, 10, 9, 30, 18, 24` for B, whichever plays first. |
| **AC-M0-22** | 7, 8 | A second test of a promotion set by a different run is refused; the same run again gives the same row and adds none; a failed test writes a row and no fossil (R-M0-17). |

## 5. The MVP 0 form of the general rules

**R-M0-12** `MVP0` Some rules tagged `MVP0` in other files name parts built later. MVP 0 builds only the form below, and
nothing else from those rules (P-2).

| Rule | MVP 0 form |
|---|---|
| R-CORE-02, `grow` | `body.py` binds the genes to the one fixed `plan` function. There is no grow step and no template. |
| R-CORE-03, INV-5, senses | `plan(input, genes)` is a pure function of the published card list and the candidate's triples in creature id order. It takes no senses snapshot and makes no draws (D-55). |
| R-CORE-06, gates | The gates are the `must` lines and `PlanError` from `plan`. Search drops rejected children. Promotion and fossil replay refuse rejected candidates. Other exceptions propagate (D-55). No sandbox limit, pain test or sleep check exists. |
| R-SEA-02, start | Derive the season seed. The input set is the train set, fixed for the whole run. No organ state is loaded. |
| R-SEA-03, birth | Season zero starts each niche with the baseline and fills its remaining slots with fresh mutations. Each later season breeds all but the last two children per niche, which are fresh mutations of the baseline (R-M0-06). |
| R-SEA-06, keep | The archive of each niche decides what is kept: one elite for each cell (R-M0-06). All candidates have the same size, so a tie goes to the smaller genome hash. |
| R-SEA-09, R-SEC-04, promotion test | One process. The wall is the loader (AC-M0-05, AC-M0-16). There is no live fossil and no shadow. One candidate for a run, not one for each niche (R-M0-06). The log of R-M0-17 stands in for the `promotion_tests` table (D-23). |
| R-DET-01, INV-8, names by hash | Genes, input sets, the setup file and the baseline file are hashed with SHA-256 over their bytes on disk, and the fossil records the hashes (R-M0-08). There is no blob store. |
| R-DET-02, R-DET-03, streams | Use SHA-256 in counter mode (R-M0-16). Each pyribs archive lasts the whole run, takes `seed=int.from_bytes(season_seed(project_seed, 0), "big")` at construction and is never sampled (D-51). |
| R-DET-09, canonical output | No canonical JSON. Files that are compared are TOML in a fixed key order with one number format (CC-DET-04). |
| R-ORG-06, mutation | No temperature: the mutation rate is the fixed `mutate_pct`, a chance for each gene. |
| R-ORG-22, fossil | One TOML file holds everything; nothing sits outside it. |

Then MVP 1 starts: the Rust engine with Wasmtime, the sandbox and Level 1 of the language. The MVP 0 TOML setup file
keeps working until the language is ready (`delivery/62`).
