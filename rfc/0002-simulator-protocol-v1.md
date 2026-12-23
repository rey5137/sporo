# RFC 0002 — Simulator protocol v1, setup additions and the economy design

- **Status:** accepted (2026-12-21, by the maintainer)
- **Affects:** R-CORE-18..21, R-M1-01, R-M1-02, R-M1-03, R-M1-06, R-LANG-04, R-LANG-08, R-LANG-09, R-IFC-04,
  R-IFC-09, R-SEC-09, R-STO-07, D-56, D-61; AC-M1-04, -05, -06, -11, -14, -25, -32, -33, -36, -38. New decisions
  D-64..D-68. Section 10 is changed by D-88.
- **Discussion:** to be opened

## Summary

This RFC fixes five things that MVP1.3 and MVP1.4 need before they start:

1. Protocol v1 between the engine and the owner's simulator process. It is newline-framed canonical JSON over stdin
   and stdout.
2. The simulator manifest and the one rule that finds it.
3. The setup-file keys that MVP 1 adds: measure scope, measure thresholds in `must`, and `[niches] by` naming a unit
   tag.
4. How registered checks and measure thresholds become gates.
5. A paper design of the economy habitat, with its freeze rule.

The fossil and bundle belong to RFC 0003 and are out of scope here.

## Motivation

D-29 makes the simulator the owner's own program in any language. That only holds if the contract is exact:

- what bytes cross the pipe;
- which bytes are hashed;
- what a failure means for the candidate.

R-M1-01 also requires one rule for finding the manifest, and the unchanged MVP 0 card file must compile (AC-M1-11).
MVP 0 opens `baseline` relative to the working directory, so "unchanged" needs a root rule. D-56 moved measures and
checks into owner code, so the protocol must carry them too. R-M1-06 asks for the economy's design on paper before any
search can see it.

## Design

### 1. Project root and the manifest lookup rule

- **Root.** The project root is the nearest directory containing a file `sporo-project.toml`. The search starts at
  the setup file's directory (after resolving symlinks) and walks up. If no directory has the file, the plan is
  refused with a stable code. In v1 that file holds only `format = 1`.
- **Manifest.** `simulate = "<name>"` names the manifest `<root>/habitats/<name>.sim.toml`. `<name>` must match
  `[a-z][a-z0-9_]{0,63}`. There is no search path and no fallback. The working directory and the environment take no
  part (R-M1-01).
- **Other paths.** Every other relative path in a setup file (`baseline`) also resolves against the root. This is why
  the unchanged card file, with `baseline = "examples/baseline_cards.toml"`, compiles at the repository root.
- **Plan hash.** The plan hash covers the manifest's raw bytes and the baseline's bytes. It does not cover their
  locations.

### 2. The simulator manifest (format 1)

```toml
# habitats/bot_matches.sim.toml
format = 1                      # R-IFC-09: unknown format refused by name
name = "bot_matches"            # must equal the file stem
version = "1"                   # owner's version string, enters SimId
protocol = 1                    # the protocol version this habitat speaks
command = ["python3", "-I", "{dir}/locm/run.py"]

[simulator]                     # hashed into SimId
files = ["locm/run.py", "../mvp0/sporo0/__init__.py", "../mvp0/sporo0/sim.py",
         "../mvp0/sporo0/streams.py", "../mvp0/sporo0/locm/__init__.py",
         "../mvp0/sporo0/locm/cardlist.txt"]

[judging]                       # summarize, measures, checks: hashed into MeasureId
files = ["locm/measures.py"]
summarize_input = ["ids", "numbers"]  # optional top-level fields, D-78

[units]
tags = { play_style = ["combo", "fast", "slow"] }

[[measures]]
name = "distance_from_50pct_win_rate"
kind = "records"
scope = "niche"                 # default; a setup line may override
[[measures]]
name = "decks_played"
kind = "records"
scope = "all"
[[measures]]
name = "changes_from_current_cards"
kind = "output"

[[checks]]
name = "cards_changed_at_most"
params = { value = "int" }

[timeouts]                      # never hashed into SimId; D-61
start_ms = 30000
case_ms = 10000
call_ms = 60000
```

**File paths:**

- Paths are relative to the manifest's directory, use `/`, and contain no `.` segments.
- `..` may appear only as leading segments.
- Entries are files only, never directories. Data files the simulator reads, such as `cardlist.txt`, must be listed.
- A duplicate path or a missing file is an error. A file may appear in both lists.

**Command:**

- `{dir}` in `command` becomes the manifest directory's absolute path at launch. This value is never hashed.
- A bare `command[0]` is resolved once at start against the engine's own `PATH`. A value that starts with `./` or
  `../` is resolved against the manifest directory.
- The resolved interpreter path is written to the run log. It is not hashed. The handshake versions stand in for it
  (Unresolved question 2).

**Settings, SimId and MeasureId.** `settings` is the canonical JSON of
`{command (as written), language, language_version, sdk, sdk_version, protocol}`. The hashes use D-62 framing:

- `files_hash(list)` = SHA-256 of the RFC 8785 object `{path: sha256-hex}`.
- `settings_hash` = SHA-256 of the RFC 8785 settings.
- `SimId = hash_tuple("sporo/simid/v1", [name, version, hash(files_hash(simulator)), hash(settings_hash)])`.
- `MeasureId = hash_tuple("sporo/measureid/v1", [hash(files_hash(judging)), hash(declarations_hash),
  hash(settings_hash)])`. Here `declarations_hash` covers `[units]`, `[[measures]]` and `[[checks]]`.
  Only when declared, include `judging.summarize_input` as `summarize_input` in this object, in declared order.
  Omission preserves MeasureId. This field never enters SimId.
- `result_key` (R-STO-07) uses `SimId` and `settings_hash` as its two simulator fields.

What changes what (AC-M1-05):

- Changing a simulator file, the version, the language or the SDK changes SimId.
- Changing only judging code changes MeasureId and keeps SimId.

RFC 0003 records both ids in the fossil. It does not redefine them.

### 3. Process and framing

**Start.** The worker starts the process:

- with an empty environment;
- with `command` as argv;
- in a fresh, empty, per-role scratch directory as its working directory.

Search workers and the judge runner get different scratch directories (R-SEC-09, R-M1-05). The process never learns
the split, the season, the niche or a candidate id. Messages carry only hashes and data.

**Framing:**

- One message is one line of UTF-8 RFC 8785 JSON ending in `\n`. Canonical JSON escapes control characters, so a
  message never contains a raw newline.
- A line over 64 MiB is malformed.
- Every request has `op` and `seq` (a `u32`). Every reply echoes `seq` and carries exactly one of `ok` or `error`.
- Stdout carries only protocol lines. The SDK moves the owner's `print` output to stderr.
- The engine reads stderr continuously and keeps the last 64 KiB for error messages. Stderr is never hashed.

**Shutdown.** The engine closes stdin. The process exits within 2 s or is killed. Its exit status is logged only.

**Numbers (R-M1-01, D-62, AC-M1-32):**

- Seeds (`u64`) are always decimal strings. So are fields typed `u64` or `u128`. The rule depends on the field's type,
  never on the value.
- An integer literal (no fraction, no exponent) larger in magnitude than 2⁵³−1 is malformed. It is never rounded
  silently.
- Floats are parsed with correct rounding. NaN, infinities, duplicate keys, lone surrogates and non-UTF-8 bytes are
  malformed.
- The engine re-canonicalizes every `ok` payload before it compares, hashes or stores it. `17.0` and `17` therefore
  store the same bytes.

### 4. Messages

Keys below are in canonical order. Hashes are lowercase hex SHA-256.

**Handshake and version negotiation.** The engine offers the versions it supports. The process picks the manifest's
`protocol` or replies `unsupported_protocol`. If the reply version differs from the manifest's, or the error comes
back, the habitat is refused with both versions named (AC-M1-36).

```json
{"op":"hello","protocol":[1],"seq":0}
{"ok":{"checks":["cards_changed_at_most"],"language":"python","language_version":"cpython-3.12.8","measures":["changes_from_current_cards","decks_played","distance_from_50pct_win_rate"],"platform":"macos-arm64","protocol":1,"sdk":"sporo-sim","sdk_version":"0.1.0"},"seq":0}
```

- `language_version` is the full version string including the implementation. It goes into SimId settings
  (R-CORE-19).
- `platform` is logged and not hashed (see Determinism).
- The registered `measures` and `checks` must equal the manifest's declarations.

**Numbers once, then seeded batches (R-CORE-18, AC-M1-04).** `load` sets the process's single tuned value. It is a
candidate's canonical run output, sent verbatim. Each later `simulate` names that value's hash. A mismatch is a
`bad_request`.

```json
{"op":"load","seq":1,"tuned":{"cards":[{"attack":2,"cost":1,"defense":1,"id":1}]},"tuned_hash":"9f2c…"}
{"ok":{},"seq":1}
{"cases":[{"case":"3b7e…","input":{"deck_a":[1,1,4],"deck_b":[7,9,9],"first":0},"seed":"13577305276111519321"}],"op":"simulate","seq":2,"tuned_hash":"9f2c…"}
{"ok":{"results":[{"turns":17,"winner":0}]},"seq":2}
```

- `results` has exactly one entry per case, in order.
- The engine chooses the batch size and does not hash it.
- A result must not depend on the batch, the position in the batch, or earlier messages. The habitat check tests
  this.
- This fits D-30 exactly: `input` is the pairing with the decks inlined, `seed` is `match_seed`, and the result is
  `{winner, turns}`.

**Summarize (D-56, D-78).** The engine sends a candidate's results with each case's units. Units and their tags are stored
input data, fixed at import, never computed from a candidate. The reply must hold exactly one record per distinct
unit.

For train, habitat check and promotion, `input` is the complete case input unless the manifest declares
`judging.summarize_input`. This must be an array of distinct strings (SP0075). Copy only those top-level
fields into the object, preserving their values. An empty array sends `{}`. A missing field is a setup error
naming the case and field. Simulation still gets the entire input. This keeps the protocol 1 message shape.
For example, with no selection declared:

```json
{"cases":[{"case":"3b7e…","input":{"deck_a":[1,1,4],"deck_b":[7,9,9],"first":0},"result":{"turns":17,"winner":0},"units":[{"id":"deck-0007","tags":{"play_style":"fast"}},{"id":"deck-0112","tags":{"play_style":"slow"}}]}],"op":"summarize","seq":3}
{"ok":{"records":[{"record":{"games":58,"turns":1012,"wins":31},"unit":"deck-0007"},{"record":{"games":58,"turns":990,"wins":24},"unit":"deck-0112"}]},"seq":3}
```

**Measures over selections (R-M1-02, R-M1-03).**

- `table` sends a candidate's unit records once. Rows are sorted by unit id, and the table is named by its hash.
- `measure` sends index vectors into that table and gets back one value per vector.
- For train scoring, a vector is the identity selection of the scope's rows.
- For the bootstrap, vectors are the engine's stratified resamples, drawn with the D-58 bootstrap key. The same
  vectors go to both the candidate's table and the baseline's table, because rows align by unit.
- A value is a JSON number, or one of the strings `"nan"`, `"inf"` or `"-inf"`, because JSON has no non-finite
  numbers.

```json
{"op":"table","rows":[{"record":{"games":58,"turns":1012,"wins":31},"tags":{"play_style":"fast"},"unit":"deck-0007"}],"seq":4,"table":"c41a…"}
{"ok":{},"seq":4}
{"measure":"distance_from_50pct_win_rate","op":"measure","selections":[[0,1,2,5],[3,3,7,9]],"seq":5,"table":"c41a…"}
{"ok":{"values":[0.0412,"nan"]},"seq":5}
{"op":"forget","seq":6,"table":"c41a…"}
```

**Output measures and checks.** These are stateless and carry both values inline.

```json
{"baseline":{"cards":[]},"measure":"changes_from_current_cards","op":"measure_output","seq":7,"tuned":{"cards":[]}}
{"ok":{"value":12},"seq":7}
{"baseline":{"cards":[]},"check":"cards_changed_at_most","op":"check","params":{"value":40},"seq":8,"tuned":{"cards":[]}}
{"ok":{"pass":false,"reason":"41 cards changed"},"seq":8}
```

**Errors.**

```json
{"error":{"case":"3b7e…","code":"owner_exception","message":"ZeroDivisionError at sim.py:88"},"seq":2}
```

The codes are `owner_exception`, `bad_request`, `unknown_name` and `unsupported_protocol`. `message` is capped at
4 KiB and is never hashed.

### 5. Fault classes (R-IFC-04, D-61)

| Event | Class | Engine action |
|---|---|---|
| No reply by the deadline; process exits; EOF | infra | Kill. Rerun in a fresh process at most 3 times, then stop the run naming the case. |
| Malformed line, wrong `seq`, wrong count, unsafe integer, error reply | infra (`InfraError`, AC-M1-04) | Same as above. Never scored. |
| A fresh-process recheck differs (R-CORE-16, R-CORE-20) | determinism failure | Stop the run, name the case, write a decision. No retry. |
| Check `pass = false` | candidate, gate | Candidate is out (INV-3). |
| A measure is non-finite on full data, or a `must` threshold fails | candidate, gate | Out. No score, retry or archive offer (AC-M1-33). |
| Handshake version or name mismatch | setup | Refuse the habitat, naming it. |

**Deadlines:** `start_ms` covers the handshake. A `simulate` batch has `case_ms × cases`. Any other message has
`call_ms`; for `measure` it is `call_ms` per selection.

**A timed-out batch** is rerun one case at a time in a fresh process, so the stuck case can be named. Each case gets
at most three reruns. Batch independence makes the split safe.

**No candidate fault from the simulator.** v1 gives the simulator no way to blame a candidate. A tuned value the rules
cannot handle must be refused by a registered check, which runs before simulation.

**Baseline.** If the baseline fails a gate, the run is refused at start.

### 6. Gate and score order for one candidate

1. Run the checks on the output.
2. Simulate every train case.
3. Summarize.
4. Evaluate the `must` measure thresholds over scope `all`.
5. Compute the score lines.

A non-finite value at step 4 or 5 fails the gate. The judge runs steps 1 and 3–5 once more on the full promotion
records before the bootstrap. A failure there is a "no" (question 4, D-67).

During the bootstrap, a non-finite value in a resample makes that resample's gain −∞. This is conservative, and it is
stored in the vault matrix as `-inf` (question 5, D-67).

### 7. Setup-file additions (TOML)

- `[niches] by` must name a tag declared in the manifest's `[units] tags`. Niches are that tag's declared values, in
  name order. Strata for the promotion test are the same values. With no `[niches]` there is one stratum.
- A `less` or `more` line may add `scope = "all" | "niche"`. Without it, the manifest's default applies. An `output`
  measure takes no scope. The compiled plan always holds the scope, plus the tag for `niche`.
  - When a niche is scored, a `niche` line uses only that niche's rows.
  - The overall score, which picks the proposal, uses all rows (MVP 0's rule, R-M0-06).
  - R-LANG-09's zero-baseline rule applies per scope value.
- A `must` line takes one of two forms:
  - `{ check = "<name>", <params> }`, with params typed by the manifest (R-LANG-08, unchanged); or
  - `{ measure = "<name>", at_least = <x> }` or `{ measure = "<name>", at_most = <x> }`, with exactly one bound,
    evaluated over scope `all`.
- `cases_per_season` is the general name for `matches_per_season`. The two compile to the same plan, and a file may
  use only one of them.
- Any other new key is an error with a line and a stable code (R-LANG-04, R-LANG-06).

The unchanged card file needs no new key. Every default comes from `habitats/bot_matches.sim.toml`.

```toml
# examples/economy.toml (D-88, D-92)
[habitat]
name = "Economy"
input = "players"
simulate = "economy"           # -> habitats/economy.sim.toml
cases_per_season = 3000

[seed]
name = "Steps"
genes = [                      # 10 is the published number; each step is about 15%
  { name = "cost_step",       each = "worker",   min = 0, max = 20 },
  { name = "rate_step",       each = "worker",   min = 0, max = 20 },
  { name = "price_step",      each = "research", min = 0, max = 20 },
  { name = "reputation_step", each = "research", min = 0, max = 20 },
]

[thrive]
must = [
  { check = "in_tier_order" },
  { measure = "lowest_type_share_with_5_unlocks", at_least = 0.9 },
]
less = [
  { measure = "longest_wait_share",     weight = 4, scope = "all" },
  { measure = "unlocks_missed",         weight = 2, scope = "all" },
  { measure = "changes_from_published", weight = 1, scale = 19 },
]
population = 20
baseline = "examples/baseline_economy.toml"

[breed]
parents_top_pct = 20
mutate_pct = 3                 # about one changed gene for each child
mutate_step_pct = 100          # a change may reach any value of the range (RFC 0006, D-92)
mix_from_parents = 2

[niches]
by = "player_type"             # clicker, idler, planner

[run]
project_seed = 7
seasons = 100
mode = "fast"

[fossil]
every = "patch"
```

### 8. `sporo habitat check` (R-CORE-21, AC-M1-06)

`sporo habitat check <setup>` uses the store's train inputs. `--cases <file.jsonl>` runs fixtures instead. Rows
marked promotion are refused (INV-2). Each failure names the case and its code. The command checks:

1. The manifest format, name, paths, listed files and declarations.
2. The handshake: protocol version, the four settings fields, and registered names equal to the declarations.
3. The R-CORE-16 sample (D-58 precheck key), run in two fresh processes, gives identical canonical bytes.
4. The same cases run singly, batched, and in reversed batch order give identical results. This catches hidden state.
5. Every reply re-canonicalizes. Unsafe integers, NaN and stray stdout are refused.
6. Every unit has declared tags with declared values. `summarize` returns exactly one record per unit.
7. `summarize`, every measure and every check run twice in fresh processes and agree. A chunk of selections gives the
   same values as single selections.
8. The baseline passes every gate.
9. With the Python SDK only: every source file the process loaded from under the manifest directory, or from a listed
   file's directory, is listed.

Fixtures for MVP1.4: one good habitat, and bad ones that each read the clock, use a global generator, keep a cache
across cases, print to stdout, return a wrong count, send malformed JSON, send a large integer as a number, hang,
crash, or use an unlisted module.

### 9. The Python SDK (`sporo-sim`)

The SDK registers functions by decorator: `@simulate`, `@summarize`, `@measure(name)`, `@measure_output(name)` and
`@check(name)`. Then it runs the loop:

- reads and writes binary stdin and stdout, so the locale does not matter;
- emits canonical JSON;
- encodes non-finite measure values as strings;
- refuses unsafe integers.

It also ships `Rng(seed)`, which implements D-63 (ChaCha20, `below`, shuffle) with the same vectors as `sporo-core`. A
habitat can then share luck rules with the engine. The economy habitat uses `Rng`. LOCM keeps `sporo0.streams`.

### 10. Economy habitat: paper design (R-M1-06, D-18, D-88)

D-88 replaced the fallback game first drafted here. The search for a permissively licensed game found Particle Clicker
(MIT, commit `d6762d54eced10cca613262072fe5b44d157aa38`). Every time, noise and headroom figure below is open until the
pilot.

**Rules.** Each second, money grows by 5 times the reputation, and data by the sum of hired workers times their rate. A
click adds data. Research costs data and adds reputation. Hiring costs money. After each purchase the price becomes
`floor(price x growth)`. The 63 one-time upgrades multiply or add whole numbers. The game has no randomness, and it earns
nothing while its page is closed.

**Genes.** `cost_step` and `rate_step` for 8 workers, `price_step` and `reputation_step` for 11 research
tiers: 38 genes. A setup file needs distinct gene names, so a research tier's start cost is its `price_step`.

- The value is `published x M[step] / 1000`, held in thousandths, with `M = 250, 287, 330, 379, 435, 500, 574, 660, 758,
  871, 1000, 1149, 1320, 1516, 1741, 2000, 2297, 2639, 3031, 3482, 4000`.
- Growth factors, upgrades, data per click, the factor 5 and the rule that shows an item are fixed.
- A tier that under 10% of the tuning players reach is left out of the baseline file and held as a constant.

**Player model.** One case is one player for 2 days and has one unit, tagged `player_type`. Traits are integers drawn by
the generator and stored in the input.

| Type | Open per day | Attends | Clicks per 10 s | Buys |
|---|---|---|---|---|
| `clicker` | 20 to 40 min | all of it | 30 to 60 | the newest affordable item |
| `idler` | 2 to 6 h | 60 s every 20 to 40 min | 10 | the newest affordable item |
| `planner` | 60 to 120 min | all of it | 20 to 40 | the best gain per cost among visible items |

- `Rng(seed)` gives exactly one draw per day, for 80% to 120% of the open time. Both sides of a pair share it.
- Income is constant between purchases, so the simulator jumps to the next purchase. A plain per-second version stays as
  a test, and both must agree on 20 players.
- Everything is integer arithmetic. A measure sums integers and divides once.

**Exact rules.**

- *Amounts* are integers in thousandths. After a purchase the cost is `floor(cost x growth)` in whole units, with the
  growth in permille. The costs, factors and constants of upgrades stay published. An upgrade multiplies first, then adds.
  A tier that the file leaves out uses its published number.
- *Time* counts open seconds only. A day has one session of `minutes x 60 x (80 + draw) / 100` seconds, rounded down,
  with `draw` from 0 to 40. Both draws come first, in day order. State carries over, and so does the count of attended
  seconds. Nothing is earned while the game is closed.
- *One second* runs in this order: money grows by 5 times the reputation and data by the workers' rates. On every 10th
  attended second, data grows by the clicks per 10 s times the data per click. Then an attending player buys. Each pass
  makes at most one research purchase, then at most one of a worker or an upgrade, until a pass buys nothing.
- *Attention.* The idler attends the first 60 s of a session and of each further interval in it. Other types always attend.
- *Seen.* An item is seen from the first second, attended or not, in which its owner holds half its cost and its
  requirements are met. It is checked after income and after each purchase. A seen item stays seen.
- *Newest* (clicker, idler): the affordable item seen most recently. Ties go to the higher published position, with
  workers before upgrades.
- *Planner.* An upgrade that raises only later research is bought as soon as it is affordable, the cheapest first.
  Otherwise the planner picks the seen item with the most gain per cost and waits for it. Gain is reputation for research
  and added data per second for workers and upgrades, where clicks per 10 s count as a tenth. Ties go to the cheaper
  item, then to the lower position. An item with no gain is never bought.
- *Records.* The longest wait is stored per player in permille of the open time, rounded down.

**Measures:**

| Measure | Kind | Definition |
|---|---|---|
| `longest_wait_share` | records, scope `all` | Mean over players of the longest open time with no first unlock (11 research tiers, 8 worker tiers; start and end count), in permille of the player's open time. |
| `unlocks_missed` | records, scope `all` | Mean number of the 19 first unlocks a player never reached. |
| `lowest_type_share_with_5_unlocks` | records | The minimum, over types present, of the share that reached 5 first unlocks. |
| `changes_from_published` | output | Number of genes that are not 10. |

The check `in_tier_order` requires the start costs of the workers, and those of the research tiers, to rise strictly.
It also fails on a table, tier or gene name that the simulator does not know, and names it.
The pilot sets the number in the `must` measure line so that the baseline clears it by 0.05.

**Baseline.** The published numbers: every gene is 10. Nobody tunes it.

**Sets.** One generator writes JSONL for each split, each from its own stream: train 1 000 players per type, tuning 300,
scratch 1 000, and promotion last. Player ids are content hashes, and import refuses any shared case or unit
(AC-M1-29). A later test uses a new promotion seed, and the old set is marked spent (D-60).

**Sample size.** The bound is `n ≥ ((1.645 + 0.84)·σ/(δ − 0.05))²`, where 1.645 gives one-sided 95% and 0.84 gives 80%
power. The whole score is a ratio, not a mean, so `n` includes 25% more. σ is the per-unit standard deviation of the
paired whole-score gain: `√n_pilot ·` the bootstrap SD of the gain, the median over 5 genomes near the baseline that pass
the gates, on train data only. With 3 000 players the test finds a true gain `δ = 0.05 + 0.051·σ` four times in five.
When σ is above 1, the promotion set has 9 000. The freeze commit records σ and δ.

**Pilot.** It uses train and tuning data only and runs no search. All of these must hold before the freeze:

| Check | Must show | If not |
|---|---|---|
| Time | 3 000 players in 10 s on one quiet core | fewer days, or 500 train players per type |
| Reach | the median clicker gets about half the unlocks at the published numbers | change the days, fix dead tiers |
| Headroom | the heuristic scores 0.08 to 0.5 on tuning | change the goals, at most twice, logged in D-88 |
| Fit | train and tuning scores of 30 genomes correlate at 0.9 or more | enlarge train |
| Gate | the baseline clears it by 0.05, and 10 improved genomes are not within 2 standard errors | move the gate |
| Bytes | `habitat check` passes, with the same bytes on macOS arm64 and Linux x86_64 | fix it first |

**Comparators.** Both are frozen before the search, scored on scratch and reported. Neither decides the pass.

- The heuristic is one shared shift for each of the four gene families, found by two rounds of one-at-a-time search on
  tuning, at most 80 evaluations.
- The best of N random genomes, with N equal to the search's own count of candidates. Each gene is uniform from 0 to 20, with
  the same gates and train set. The report gives how many passed the gates.

**Freeze rule (AC-M1-38).** One commit adds `habitats/economy/FREEZE.toml`. It holds the SHA-256 of:

- the player model sources;
- the judging sources;
- `examples/economy.toml` (targets and gates);
- the baseline file, the published-number table and the game's commit;
- the heuristic genome and the pilot's log, with N and the random genomes' seed;
- the generator source, the seed of every set, and the generated promotion set's hash;
- δ and σ.

No economy run may start unless `HEAD` contains that commit and every hash still matches. Changing a frozen input
needs a new freeze commit, spends the old promotion set and starts a fresh run. The R-M1-06 report gives the
baseline's raw measures, N, and the best of N random genomes on the same budget.

## Determinism and safety

**Where each random number comes from:**

- Simulator luck comes only from the case's stored seed (R-CORE-15). The season seed never reaches the simulator.
- Precheck and recheck samples come from D-58 keys.
- Bootstrap vectors come from the D-58 bootstrap key.
- The economy's luck comes from the SDK's `Rng`, which is version-pinned through `sdk_version`.

**What cannot change results:** batch size; position in a batch; which worker thread or process ran the case; how
selections are chunked; the interpreter's install path; timeouts. Each is either tested by `habitat check` or kept out
of every hash.

**Second run, same bits.** Replies are re-canonicalized and stored. A replay reads stored results and calls no owner
code (AC-M1-21).

**Python hash salt.** The empty environment leaves Python's string-hash salt random per process. That is deliberate:
a hidden dependence on set order then shows up in fresh-process rechecks. The cost is that a rare dependence can slip
past a small sample.

**Platform.** It is not in SimId, so runs can be compared across platforms (AC-M1-28). A difference in the platform's
math library would show up in the AC-M1-28 golden comparison, not in SimId.

**INV-2.** The protocol never names a split. Only the judge runner's own instance, in its own scratch directory, sees
promotion cases. The judge refuses to test if its handshake gives a SimId different from the run's.

**INV-3.** Gates come from registered checks and thresholds. The simulator cannot cull a candidate.

## Compatibility

- The MVP 0 TOML compiles unchanged once the repository root has `sporo-project.toml` and
  `habitats/bot_matches.sim.toml`, and the baseline sits at the root-relative path.
- MVP 0's Python code is untouched.
- The manifest, the project file and the protocol each start at version 1. Readers refuse unknown versions by name
  (R-IFC-09).

## Alternatives

| Alternative | Why it lost |
|---|---|
| Length-prefixed or binary framing | Harder in every language. Canonical JSON is already the hashing format. |
| Resolving `simulate` relative to the setup file's directory | Breaks the unchanged card file's working-directory-style `baseline` path. |
| Using the git top level as the root | Depends on `.git`, worktrees and exported tarballs. |
| Sending the tuned value with every batch (the literal R-CORE-18 wording) | Works, but repeats the value. The plan row asks for "once". |
| A `candidate_fault` reply from the simulator | Lets an owner bug silently remove candidates, and lets an unregistered rule act as a gate. |
| Platform in SimId | Makes byte-identical fossils across runners impossible (AC-M1-28). |
| Only major.minor of the language version | Cheaper reruns, but a patch release can change library behaviour unseen. |
| Running measures in a separate process from the simulator | No gain for trusted owner code. Fresh-process rechecks already cover state. |
| Do nothing | MVP1.3 and MVP1.4 cannot start: no lookup rule, no wire format, no SimId. |

## Resolved questions

1. **The root marker.** Decided: `sporo-project.toml` found by walking up from the setup file, with manifests at
   `<root>/habitats/<name>.sim.toml` (D-65). Rejected: setup-directory-relative paths.
2. **Finding the interpreter.** Decided: resolve a bare `command[0]` on the engine's `PATH`, log the path, and hash the
   handshake versions (D-65). Rejected: manifest-relative or absolute programs only.
3. **`changes_from_current_*` and `*_changed_at_most`.** Decided: owner-coded `output` measures and checks (D-67).
   Rejected: an engine built-in count.
4. **Gates on promotion records.** Decided: re-check every gate once on the full promotion records; a failure is a "no"
   (D-67). Rejected: train-only gates.
5. **A non-finite resample.** Decided: count it as gain −∞, stored as such (D-67). Rejected: abort the test as a "no".
6. **Economy baseline tuning.** Decided: closed-form rates plus one time-boxed hand pass of at most 20 evaluations, on
   a separate tuning set (D-68). Rejected: closed-form only. Changed by D-88: the baseline is a real game's published
   numbers.

## Spec edits on acceptance

- **D-64 (new): Protocol v1.** Newline-framed RFC 8785 messages, `seq`, the op list, number rules, the fault table and
  timed-out batch splitting.
- **D-65 (new): Project root and manifest lookup.** `sporo-project.toml`, `habitats/<name>.sim.toml`, root-relative
  setup paths, and manifest format 1.
- **D-66 (new): SimId, MeasureId and settings hash derivation v1.** RFC 0003 records these ids and does not redefine
  them.
- **D-67 (new): Measure kinds and scopes.** `must` thresholds, gate order, gates re-checked on promotion, non-finite
  resamples set to −∞.
- **D-68 (new): Economy fallback design and freeze rule** (§10).
- **R-CORE-18:** tuned numbers once per process via `load`, then batches.
- **R-M1-01:** cite D-65.
- **R-M1-02:** define scope (`all`, `niche`) and kinds (`records`, `output`). D-56 then reads "a records measure turns
  unit records into one number".
- **R-LANG-04:** the MVP 1 key set (`scope`, `at_least`, `at_most`, `cases_per_season`) and root-relative paths.
  **R-LANG-08:** the `measure` form of `must`. **R-LANG-09:** per-scope zero baseline.
- **R-IFC-09:** add the simulator manifest, the project file and the protocol to the versioned formats.
- **R-SEC-09:** the working directory is a per-role scratch directory; `{dir}` is passed in argv.
- **R-STO-07:** name `settings_hash` as defined in D-66.
- **AC-M1-06:** add batch-order, chunking and listed-file checks.
- **`concept/13` §5:** point to RFC 0002 §10.
- **`docs/plan/mvp-plan.md`:** MVP1.3 adds `sporo-project.toml` and `habitats/bot_matches.sim.toml`; the RFC 0003
  bullet says it records SimId and MeasureId rather than defining them.

## Spec gaps found while drafting

- MVP 0 opens `baseline` relative to the working directory, so AC-M1-11 ("unchanged") needs a root rule (question 1, D-65).
- R-CORE-18 says one message carries the numbers and a batch; the MVP1.4 row says "send numbers once, then seeded
  batches". This RFC follows the plan.
- R-CORE-19 puts settings inside SimId, while R-STO-07 keys on SimId and a settings hash separately. D-66 makes both
  consistent.
- D-56 says a measure turns unit records into a number, but `changes_from_current_cards` and
  `cards_changed_at_most` in the unchanged card file read the candidate's output. Hence the `output` kind.
- "Scope" and "unit tag" (R-M1-02) are not defined anywhere in the spec. §7 defines them.
- The plan says RFC 0003 fixes SimId and MeasureId, but MVP1.4 needs both earlier. D-66 settles them here.
