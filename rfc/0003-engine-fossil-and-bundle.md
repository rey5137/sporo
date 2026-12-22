# RFC 0003 — The engine fossil and its bundle

- **Status:** accepted (2026-12-22, by the maintainer)
- **Affects:** R-IFC-07, R-IFC-09, R-M1-05, R-M1-07, R-STO-04, R-ORG-22, RFC 0001, D-74, D-79; AC-M1-20, -24, -28,
  -36, -37. New decisions D-80..D-82.
- **Discussion:** to be opened

## Summary

This RFC fixes three things that MVP1.15 needs before it starts:

1. The engine's fossil file: one small TOML file, format 1 of its own sequence, named by its content.
2. The bundle: the same file followed by the blobs it names, in one portable file that can be checked without a store.
3. When `sporo run` writes a fossil, what the store keeps for it, and two commands: `sporo fossil check` and `sporo
   fossil export`.

Signing, approvals, the live fossil and season replay (MVP1.16) are out of scope.

## Motivation

A promotion pass prints a line and leaves nothing a person can commit. R-IFC-07 sketches a file, but the sketch cannot
be built as it stands:

- Its `id` holds a date, and it has no SimId, MeasureId, guarantee or template hash (R-M1-07).
- Its `body` is one WASM file per winner. In MVP 1 all winners share one component and differ in their genes (D-22).
- Its `[signature]` sits inside the file it signs, while R-IFC-09 forbids rewriting a fossil.
- RFC 0001 leaves open how an engine fossil is told apart from an MVP 0 one.
- `.sporo/` is not in git. A committed fossil whose blobs live only there dies with that folder.
- The store never saves the template's component or manifest, only hashes derived from them. A stored winner cannot be
  grown again from the store alone.

## Design

### 1. The file

`<root>/fossils/<simulate>-<id>.toml`, where `<simulate>` is the setup's `simulate` name (RFC 0002 §1) and `<id>` has
64 lowercase hex digits. The values below only show the shape. `…` shortens a hash.

```toml
[engine_fossil]
format = 1
id = "5b1e…"
engine = "0.1.0"
derivation = 1
run = "c07d…"
candidate = "91aa…"
plan = "9c1e…"
template = "e77d…"
genome = "51b0…"
body = "0a4c…"
senses = "4413…"
senses_mode = "frozen"

[birth]
project_seed = "42"
season = 17
season_seed = "5d1c…"
niche = "slow"
child = 4
kind = "bred"
parents = ["77b2…", "d3e0…"]

[simulator]
name = "bot_matches"
sim_id = "8f20…"
settings = "6e91…"
language = "python"
language_version = "3.13.1"
sdk_version = "0.1.0"
guarantee = "checked"

[sandbox]
settings = "b2e8…"
runtime = "wasmtime"
runtime_version = "52.0.0"
toolchain = "1.100.1"
world = "sporo:body/number-tuning@0.1.0"
fuel = "1000000"
memory_pages = 64
table_elements = 10000

[judge]
version = 1
measure_id = "30c9…"
score_plan = "a779…"

[train]
inputs = "a0ce…"

[[train.scores]]
score = { bits = "f64:3fd0000000000000", text = "0.25" }
lines = [
  { measure = "decks_played", scope = "all", direction = "more", baseline = { … }, candidate = { … }, gain = { … } },
]

[[train.scores]]
niche = "combo"
score = { … }
lines = [ … ]

[promotion]
inputs = "a59f…"
settings = "7d3d…"
test = "f190…"
resamples = 10000
lower_index = 500
minimum_gain = { bits = "f64:3fa999999999999a", text = "0.05" }
units_per_stratum = 20
units_total = 60
units = 72
verdict = "pass"
lower = { … }
whole = { … }

[changes]
"creatures.12.attack" = [3, 2]

[blobs]
plan = "…"
baseline = "…"
genome = "…"
template_manifest = "…"
template_component = "…"
simulator = "…"
simulator_settings = "…"
output = "…"
```

**Fields.**

- Hashes are 64 lowercase hex digits. Every derived hash uses the existing rules (D-63, D-66, D-74, D-79). This RFC
  adds one tag, `sporo/fossil/v1`.
- `project_seed` and `fuel` are `u64` values, written as unpadded decimal strings because TOML integers are signed.
- `engine` is the SemVer version in the run id (D-63). `derivation` is the one of D-62.
- `kind` is `baseline`, `fresh` or `bred`. `parents` are candidate ids in draw order, repeats kept. With no declared
  niches, `niche` is the empty string.
- `guarantee` is `checked`: the simulator is the owner's process and only the checks of R-CORE-16 and R-CORE-20 stand
  behind its results (P-4). A sandboxed simulator would write `enforced`, which needs a new format.
- `train.scores` starts with the overall score, which has no `niche` key. The niches follow in byte order. Without
  declared niches there is only the overall entry.
- Each entry holds the plan's `less` lines, then its `more` lines, in plan order. `scope` is `all` or `niche`.
  `baseline` and `candidate` are the raw measure values. With `n` the normalized value of R-SEA-06, `gain` is `1 - n`
  for `less` and `n - 1` for `more`. The score is the weighted mean of the gains, in the judge's own arithmetic. The
  baseline's score is 0 (AC-M1-14).
- A real number is written as `bits`, the encoding of D-74 item 10, and `text`, its RFC 8785 number form, except that
  negative zero is `-0`. Only `bits` is compared. A reader refuses a `text` that does not match. Every real number in
  a fossil is finite.
- `promotion` holds what the judge runner's reply holds (D-79 item 10) plus the public constants of the test, which
  give the `settings` hash together with the judge version. So a later engine can still say which bar the winner
  passed. Nothing is read from the vault.
- `sandbox` holds the pins that can vary. Format 1 fixes the five switches of `sporo/sandbox/v1` at their R-DET-07
  values: fuel counting, NaN canonicalization and epoch interruption on, relaxed SIMD and copy-on-write off.
- `changes` lists each gene that differs from the baseline, as `[baseline, winner]`, in byte order of the gene path.
  In a pull request this is the balance patch itself. With the baseline it gives back the whole genome.
- `blobs` names the parts of the bundle by the SHA-256 of their bytes (§3).

**Left out on purpose:** the date, host, any path, the worker count, case or unit ids, and the owner's simulator
files. The simulator settings blob holds `command` as the manifest writes it, so a manifest should not name a local
path.

### 2. Canonical bytes, the id and versions

**One spelling.** Tables and keys come in the order shown. Every string value is a basic string, and only `"`, `\` and
control characters are escaped, as `\"`, `\\` and `\u00XX` with lowercase hex. The keys of `[changes]` are always
quoted. Files are UTF-8 with LF line ends and one final LF. The writer is part of the format and does not depend on a
TOML library's output. Golden files pin it, including an escaped name, a negative zero and very small and large
numbers. A reader parses the file, writes it again and refuses it unless the bytes are equal. A checkout that turns LF
into CRLF therefore breaks a fossil, so the repository sets `fossils/*.toml -text` in `.gitattributes`. The error
message says so.

**Id.** `id` = `hash_tuple("sporo/fossil/v1", [bytes])`, where the bytes are the file with the `id = …` line of
`[engine_fossil]` and its LF removed. The id covers every other byte: an edited number is found with no store at hand,
and the same run gives the same file and name (INV-1). It is a check against accidents, not a signature. Whoever edits
a file can also compute a new id.

**Bundle hash.** `bundle_hash` = SHA-256 of the whole fossil file. The file names every blob by hash, so this one
value fixes the entire bundle. It is what an approval will sign (R-IFC-08).

**Telling formats apart.** A reader looks at the top-level tables before anything else:

| It finds | It does |
|---|---|
| `[engine_fossil]` with `format = 1` | reads it |
| `[engine_fossil]` with another or no `format` | refuses, naming the file and the value |
| `[fossil]` | refuses, naming an MVP 0 fossil and its format, and points to `sporo0` |
| neither or both | refuses: not a fossil |

A separate table name starts a sequence of its own, as RFC 0001 asks. An MVP 0 reader finds no `[fossil]` table and
refuses too.

**Every change raises the format.** RFC 0001 lets an optional key be added within a format. The engine's sequence does
not: a reader that skips an unknown key could not verify the id or the canonical bytes. Any new key, value of `kind`
or `guarantee`, or blob role is format 2 and needs an RFC. Later engines keep a reader and writer for each released
format.

**Signature.** There is no `[signature]` table. When signing arrives, the engine's signature over `bundle_hash` goes
into a file of its own next to the fossil, as the owner's approval does (D-3). The fossil keeps its bytes.

### 3. The bundle

| Role | Bytes | Proves |
|---|---|---|
| `plan` | compiled plan (canonical JSON) | `plan`, `score_plan` |
| `baseline` | canonical baseline document (D-74 item 8) | the baseline value hash in `body` |
| `genome` | canonical genes | `genome`, `changes` |
| `template_manifest` | canonical manifest | `template`, `toolchain`, `world` |
| `template_component` | the `.wasm` | `template` |
| `simulator`, `simulator_settings` | the preimages of D-66 | `sim_id`, `settings`, the language fields |
| `output` | canonical tuned numbers | what the body must give again |

**Large integers.** The baseline and the manifest are stored with integers of magnitude 2^53 or more as strings (D-74
item 8). Growth needs numbers. Before growth, read a string in a baseline field without a choice rule, or in an
integer rule's bound, as a canonical decimal `i64` of that magnitude, and refuse anything else. The golden bundle has
such a value.

**What a bundle cannot prove.** The plan's `baseline_hash` names the owner's original file, which is not in the
bundle. `measure_id`, the raw measure values and `[promotion]` are recorded, not proved.

These parts are enough to grow the winner's numbers again (promise 2 of `engine/24` §1). They do not include train
cases, results or recorded measures. Those hold the owner's data and unit ids, may have an end date (R-STO-05) and
stay in the store. They also do not include the owner's simulator. `sim_id` tells whether a given checkout of it is
the same one.

**File.** A bundle is one uncompressed file, `<simulate>-<id>.sporo-bundle`:

```
{"files":[["fossil",<size>,"<sha256>"],["plan",<size>,"<sha256>"],…],"format":1,"kind":"sporo-bundle"}\n
<bytes of the fossil file><bytes of plan>…
```

The first line is RFC 8785 JSON. The files follow with nothing between them: the fossil first, then the roles in the
order of `[blobs]`, all present even if two are equal. The reader checks `kind` and `format` first, then refuses a
wrong size, hash, order or role, missing bytes and trailing bytes. It never uses a name from the file as a path. It
refuses a header above 64 KiB or a total above 256 MiB before allocating. Same fossil, same bundle bytes.
A fossil file, alone or in a bundle, is at most 4 MiB (D-81, amended 2026-12-22).

### 4. Creating a fossil

**Before the test.** The test spends the promotion set (D-60), so whatever can fail comes first. After the last season
and before asking the judge runner for `test`, `sporo run`:

1. puts the template's component and canonical manifest in the blob store. The other blobs are already there;
2. builds every part of the fossil except `[promotion]` and the id;
3. runs the checks of §5 on it, growing the output again.

A failure stops the command before the claim, so the set stays unspent and a repeat can still test the run.

**After a `pass`.** Then it does this in order:

4. Add `[promotion]` and the id. Read the bytes back through the ordinary reader.
5. Save the fossil file as a blob, then insert the `fossils` row and set it to Proposed in one transaction (R-STO-03).
6. Write `fossils/<simulate>-<id>.toml`: first the fixed temporary name `.<simulate>-<id>.tmp` in the same folder,
   synced, then a rename without replacing. A repeat replaces a leftover temporary file, and every error path removes
   it. An existing fossil with the same bytes is a success. Other bytes under that name are an error and stay
   untouched.
7. Print `fossil fossils/<name>` after the promotion line.

`fail`, `undefined` and an untested run write no fossil. A person commits the file (R-REL-07, INV-4).

**Crash and repeat.** The verdict is already recorded, so a repeat costs no second test. Running the same setup again
replays the verdict and repeats these steps. Each finds its work done or finishes it. A row that is already Proposed,
or later Live or Retired, counts as done, and its status never moves back. This is the one exception to "running a
tested setup again writes nothing" (D-79 item 12).

A repeat must be the same run: the same engine version, train inputs and simulator identity. After an upgrade or a new
train import it is another run, and a crashed fossil step can only be finished by going back. The message after a
failed step 4 to 7 says so.

**Deleting the file** does not reject the proposal: the next repeat writes the same bytes again and the store keeps
its data. A command that retires a proposal comes later.

**What the store keeps.** A proposed fossil is a root (R-STO-04). Its row links to:

- the candidate, and through it the genome, parents, seasons and plan;
- every body run and score of the run's seasons, the baseline's included, and through these the train results and
  their cases;
- the state after each season;
- every blob in `[blobs]`.

So both the fossil's scores and its whole season history replay from the store without the owner's code (R-DET-14,
MVP1.16). Links are fixed when the row is first inserted, so a shorter list could not be extended later.

Collection must not run between the last season and the row. An elite today links neither its body run nor its score.
From MVP1.15 it links both, and the baseline's.

`Fact::Fossil` gains the list of blob hashes in its payload, and `references` returns it. The `fossils` table does not
change, so store layout 2 stays. An engine built before MVP1.15 would not see the list, so it must not collect a store
that holds a fossil. No such engine was released and no command collects yet. The signature column stays empty.
Promotion rows and test outputs stay in the vault under D-79.

### 5. Commands

- **`sporo fossil check <file>`** takes a fossil or a bundle. It tells them apart by content, not by name.
  1. Read the format, canonical bytes and id.
  2. Derive again every hash the file alone determines: sandbox settings, season seed, run, candidate and test key.
  3. Load the blobs, from the bundle or from this project's store, and hash each one. Derive again everything in the
     "Proves" column above, and compare the readable copies. Compute each gain and score again from the raw values and
     the plan. With a store, also judge the saved recordings again and compare every value.
  4. Grow the genome in the sandbox with the pinned settings and compare the output bytes with `output`.

  Hashes are derived from the file's pins, never from the constants of the running engine. Today's derivations of the
  sandbox hash and `run_key` and the manifest reader use the engine's own Wasmtime version, so MVP1.15 passes it in.

  It prints one line, `fossil <id> ok` with a store or `fossil <id> ok (measures and promotion recorded, not proved)`
  for a bundle, or stops at the first difference and names it. It never starts the simulator, a measure or the judge
  runner and writes nothing. If the engine carries another Wasmtime version than the pin, it runs step 4 on its own
  version and names both in the output. Equal output is then expected but checked, not promised (`engine/24` §1). A
  bundle needs no project and no store.
- **`sporo fossil export <fossil> <bundle>`** runs the same check, then writes the bundle. It refuses to replace a
  file.

There is no import. A bundle cannot stand in for the season history that a store row links to, and `check` reads it
directly. New messages take the next free codes from SP0086.

## Determinism and safety

- No random choice is added. The same setup and inputs give the same fossil for any worker count (AC-M1-24).
- SimId includes the interpreter's version (D-66). Runs on two Python versions are different runs with different
  fossils. The golden run of AC-M1-28 needs one exact Python version on every runner.
- The search never sees the fossil. Its first parts are built after the last season has closed, and the rest after the
  verdict.
- **Promotion wall (INV-2).** The fossil step holds no `PromotionCap`. It can publish only the fields of a reply type
  that cannot carry a case, unit or raw measure.
- **Only an approved fossil acts (INV-4).** A proposed file changes nothing in the app. `check` runs the component
  only in the sandbox, with no imports beyond the fixed world. A fossil from a stranger can waste at most the pinned
  fuel and memory. `check` therefore refuses pins above the engine's own limits.

## Compatibility

- No engine fossil exists, so nothing breaks. MVP 0 fossils stay with `sporo0`, which keeps reading them.
- Stores of layout 2 keep working. A run tested before MVP1.15 gets its fossil when it is run again, if its engine
  version still matches.
- A golden fossil and bundle of format 1 enter the test suite. Every later engine must read and check them (R-IFC-09).
- A fossil's body replays on later engines. Its season replays only on the engine that ran it (R-DET-14).

## Alternatives

- **`[fossil]` with a `kind` key.** An MVP 0 reader would take `format = 1` for its own layout and fail later with a
  wrong message.
- **An id from the run, candidate and test hashes, as in MVP 0.** It names the same thing but does not notice an
  edited score.
- **The bundle is the tracked file.** It would keep every part in git, but adds a binary of roughly the component's
  size per fossil and hides the balance patch from review. A project that wants it can commit an exported bundle.
- **A tar or zip file.** Both have headers with times, owners and optional fields. One canonical form would need as
  many rules as the format above, plus a dependency.
- **All genes in the file.** Complete without the baseline, but hundreds of lines for a card set and no visible patch.
- **Do nothing.** A winner would exist only in a folder that git ignores.

## Resolved questions

All seven were accepted as recommended.

1. **The table name.** Decided: `[engine_fossil]` with its own `format = 1` (D-80). Rejected: `[fossil]` with a `kind`
   key.
2. **The signature.** Decided: a separate file later, so a fossil never changes (D-80).
3. **Strict format.** Decided: any new key raises the engine's format, unlike RFC 0001 (D-80).
4. **What git holds.** Decided: only the TOML file. The bundle is made on request (D-81).
5. **How much the store keeps.** Decided: the run's whole history, so its seasons still replay after collection (D-82).
   Rejected: only the winner and the baseline. That takes far less disk, but then only the body replays.
6. **What the bundle leaves out.** Decided: train data, recorded measures and simulator files (D-81).
7. **The two commands.** Decided: both in MVP1.15, since the round trip of AC-M1-20 needs them (D-82).

## Spec edits on acceptance

- **D-80 (new): Engine fossil format 1.** Table name, fields, canonical bytes, id, strict versions, no signature
  inside.
- **D-81 (new): Bundle format 1.** Parts, framing, limits, what is left out.
- **D-82 (new): Fossil creation, retention and commands.** The order of §4, the store links, `check` and `export`.
- **D-63:** add the tag `sporo/fossil/v1`.
- **D-79 item 12:** a repeated run may finish or restore the fossil.
- **R-IFC-07:** replace the example with this format. Move the signature to a separate file.
- **R-IFC-09:** add the bundle to the versioned formats.
- **R-M1-05, R-M1-07:** cite D-80 to D-82.
- **D-74 item 11:** an elite also links its body run and score and the baseline's.
- **R-STO-04:** list what a proposed fossil keeps.
- **`engine/21` §1:** the `fossils` row gains its blob list.
- **AC-M1-20:** add an edited byte, an edited score, a large integer, another Wasmtime pin, a bundle checked without a
  store, and the regrown output.
- **AC-M1-28:** one exact Python version for the golden run.
- **AC-M1-37:** add a crash at each step of §4, a repeat, and a conflicting file.
- **`docs/architecture/02` §5.4:** the signature is not added to the file. Fossil replay of the body is `sporo fossil
  check`.
- **`docs/architecture/04` §8.2:** the fossil row names both sequences, and the bundle gets a row.
- **`docs/plan/mvp-plan.md`:** MVP1.15 names both commands.

## Spec gaps found while drafting

- The store keeps the hash tuple of a body, not the component behind it. §4 step 1 closes this.
- Test settings and sandbox pins exist only as constants in the engine. The file now records them (§1).
- `engine/22` and `docs/architecture/02` §5.4 add a signature to the file, while R-IFC-09 forbids rewriting it (§2).
- RFC 0001's optional keys conflict with a reader that insists on canonical bytes (§2).
- AC-M1-28 compares one golden fossil on every runner, while SimId depends on the Python version.
