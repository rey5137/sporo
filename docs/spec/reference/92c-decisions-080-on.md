# 92 — Decisions D-80 on

**Covers:** why each design choice in D-80 on was made: fossils, the two games, the language and the MVP 1 gate.
**Read when:** a rule or a decision points to one of these ids. The index is `reference/92`.
**Owns:** nothing: `D-n` belongs to `reference/92`, and this file holds part of it.

---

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

**D-98 — The stated case count is checked against the train set.** Approved 2026-12-25 (MVP 1 gate).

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

**D-99 — A promotion set too large for a request is refused before the claim.** Approved 2026-12-25 (MVP 1 gate).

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

**D-100 — Fuel is the only stop for a body in MVP 1.** Approved 2026-12-25 (MVP 1 gate).

The engine sets an epoch deadline on every guest call and classifies an interrupt as an infra error (R-DET-06), but no
command starts the timer. Fuel bounds every guest instruction, and the number-tuning template's host calls do bounded
work. The timer is started when a template can make a host call without a bound.

→ R-DET-06, AC-M1-08.
