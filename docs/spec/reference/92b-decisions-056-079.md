# 92 — Decisions D-56 to D-79

**Covers:** why each design choice in D-56 to D-79 was made: the MVP 1 engine, up to the judge runner.
**Read when:** a rule or a decision points to one of these ids. The index is `reference/92`.
**Owns:** nothing: `D-n` belongs to `reference/92`, and this file holds part of it.

---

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
