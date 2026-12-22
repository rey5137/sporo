# Architecture 02 — Key Flows and Determinism

**Covers:** §5 the flows that cross parts: a season, staged testing, the promotion test, fossil creation and replay,
an AI child, shadow and approval, runtime fallback; §7 how determinism is built in: the stream tree, where impurity is
allowed, canonical bytes, the replay engine and replay across versions.
**Index:** [`ARCHITECTURE.md`](ARCHITECTURE.md). Non-normative: rules live in `docs/spec/`.

---

## 5. Key flows

In every diagram, `S` is the scheduler, `W` a worker, `J` the judge's private runner, `P` the proposer, `DB` the
metadata store and `B` the blob store. "blob, then row" always means R-STO-03.

### 5.1 One season, end to end

The scheduler runs a loop with no memory of its own: read the season row, call the transition function for its
state, write what it returns (ARCH-3). Steps follow `engine/23` §2.

```
 S: read season row (state = planned)
 |
 |-- start  (R-SEA-02)   seed = derive(project_seed, season_no)            pure
 |                       freeze train input set -> inputset_hash           B, DB
 |                       load each organ's state blob (last season's hash)
 |                       organs.senses(state) -> senses snapshot -> hash   blob, then row
 |                       organs.policy(state, season plan): shares, change size, K
 |                       fold in late arrivals up to the cut-off (AI answers, outcomes) -> decision rows
 |
 |-- birth  (R-SEA-03)   for each niche, in sorted order:
 |                         parents <- archive.elites(niche)
 |                         children <- variation organs (breed, later sleep), each with its own stream
 |                         + fresh children from the seed + joined AI children
 |                       write genomes and candidate rows (family tree)
 |
 |-- grow   (R-SEA-04)   body in cache? reuse : plan a build job (code road only)
 |                       failed build -> log blob, child is out
 |
 |-- test   (R-SEA-05)   one job per child -> queue -> W (see 5.2)
 |                       S checks each result before it writes it (R-SEC-02)
 |
 |-- score  (R-SEA-06)   judge library: gates first, survivors ranked, each line / baseline
 |                       archive.insert(niche, scorecards) -> elites rows
 |
 |-- observe (R-SEA-07)  each organ: new_state = observe(old_state, season results)   pure
 |                       state blob, then its hash on the season row
 |
 |-- sleep  (R-SEA-08, MVP 3, night only)   simpler children enter the next season's birth
 |
 |-- propose (R-SEA-09, on schedule)        see 5.3
 |
 +-- close               the next season row is written as `planned`
```

What makes this safe to crash anywhere: every job has a hash key, every result is insert-if-missing, and the state
moves only by compare-and-set. Running a step twice finds the first run's work (R-SEA-01, R-SCL-02).

What makes it replayable: the only inputs of each step are the season row, the plan, the stores and the decision
rows. No step reads the order in which jobs finished; results are read back in logical order (niche, child number).

### 5.2 Staged testing: one job, one child

```
 S --job(child, inputset, senses, limits)--> queue --claim(attempt n)--> W
                                                                         |
   W: stage A   5 smoke inputs  ----------- gate fails? --> finish(gate failure) and stop
        for each input:
          run_key known?  yes -> reuse the row                      (INV-8)
                          no  -> body.plan(input, senses) in the run sandbox      B2
                                 output checked against the output type
                                 output -> canonical JSON -> hash                  R-IFC-02
          result_key known? yes -> reuse
                            no  -> simulator(output, input, input's seed) -> case result   (6.3)
      stage B   all train inputs of the niche ---- gate fails? --> stop
      stage C   every confirmed pain test on all saved inputs (MVP 2) -- fails? --> stop
      measures over case results -> raw measure values
   W --finish(job_key, attempt n, result hash) + batch of run rows--> S
   S: attempt still n?  no -> drop (R-SCL-01)
      check shapes and hashes, then write: blobs, then rows (R-SCL-04)
```

Design points:

- **The worker computes, the scheduler writes.** From stage 2 the worker holds no database handle (R-SEC-02). At
  stage 1 the same split exists as a function boundary, so stage 2 changes wiring, not logic.
- **Gate order is cheapest first.** Sandbox limits and an `err` result are met while running; `must` lines and pain
  tests are checked on the outputs. All are the same `Gate` trait (§6.1).
- **An infra error is not a result.** It goes back to the queue and leaves a decision row (R-DET-06, R-IFC-04).
- **Scores are not computed in the worker.** The worker returns raw measures. Normalization and ranking happen in
  the score step, keyed by the score plan, so a changed weight re-scores without re-running (R-STO-02).

### 5.3 The promotion test with the private runner

```
 S: schedule says "propose" for niche N
 |   pick the niche's best survivor (ties: R-SEA-06)
 |   another proposal of N in shadow? yes -> skip (R-SEA-09)
 |
 S --request(candidate body ref, live fossil ref, baseline ref, score plan, test stream key)--> J
                                                                                        B4
   J (separate process; holds PromotionCap, from MVP 2 also the vault key):
     check run, candidate, simulator and set, then claim -- spends the set and closes the run (D-79)
     open the promotion input set                      -- no other code can (L-9)
     run candidate, live fossil and baseline on every promotion input
       (own sandbox instances; own simulator instances; outputs stay in the vault)
     pair the results input by input                   -- same inputs, same input seeds (R-CORE-15)
     paired test per the score plan's promotion policy -- a paired bootstrap in MVP 0 (6.9, D-35)
     append one row to the promotion ledger            -- which set, which candidate, which run
 J --verdict{vs_live: pass|fail, vs_baseline: pass|fail, totals per thrive line}--> S

 S: both pass -> build the fossil bundle (5.4), state = proposed
    else      -> the verdict row is kept; no fossil. Nothing else leaves J.
```

Design points:

- **The verdict type has no field that could carry an input or an output.** It is a fixed record of booleans and
  totals. A promotion failure in `sporo debug` shows a category and a count (R-ARC-07).
- **The baseline's promotion values are computed here and stay here.** The search only ever divides by the
  baseline's train values (R-M0-05).
- **The simulator is started fresh by the judge.** A simulator keeps no state between calls (R-CORE-16), but the wall
  does not rely on that: the judge never shares a simulator instance with the search.
- **The ledger makes repeated attempts visible.** Every use of a promotion set is counted, so a rule on repeated
  runs, such as D-35's one test for each set, has the count it needs.
- **MVP 1 already spawns the runner** (D-59, D-79). `sporo run` asks it to `check` the set before the first season and
  to `test` the best candidate against the baseline after the last. The other parts of the wall are `PromotionCap`
  and a test that the search gives the same bytes without promotion data (FF-5), the same shape as AC-M0-05 and
  AC-M0-16. The live fossil comparison and the encrypted vault come later.
- **The claim comes before the first case.** A crash, a timeout or a “no” cannot win a second try on the same
  inputs. The same test key finishes an interrupted test on the frozen set or replays a recorded one from its matrix.

### 5.4 Fossil creation and replay

```
 create:   before the test, S gathers by hash: plan, baseline, genome, template, simulator ids,
           output, season seed, parents, pins; it checks them and grows the output again  D-82
           score block  <- the candidate's train scorecard + the judge's verdict totals
           fossil_id    <- hash of the file without its id line (never a time)         D-80
           bundle_hash  <- SHA-256 of the canonical fossil file
           blob, then fossils row (state = proposed)
           file written into the registry folder; a person commits it                  R-REL-07
           Later: S --bundle_hash--> signer --engine signature--> a separate file (the fossil never changes)

 check:    sporo fossil check <fossil or bundle>  (MVP 1: ids, scores, body regrown)    D-82

 replay:   sporo replay <fossil>
           read the file -> check format version and pins                              (8.2)
           fetch every blob it names; re-hash each; a mismatch is refused by name
           level 1  re-run the stored body on the stored inputs with the pinned sandbox settings
                    compare each canonical output hash with the stored run row         R-DET-12
           level 2  re-run the judge library on those outputs with the pinned judge version
                    compare the scorecard with the fossil's score block
           report: equal, or the first input where bytes differ
```

Replay never rebuilds and never calls the AI (R-DET-12, INV-6). Rebuilding from source is a separate audit command
that compares a fresh build's hash with the stored one and only reports.

### 5.5 An AI child: async, cached, budgeted (MVP 2)

```
 season n, birth:
   S: breed plans k AI children (share of children, R-AI-04; paused niches skipped, R-AI-06)
      for each: prompt_hash = hash(prompt, model, settings), sample_no from the child's stream
   S --request(ProposeReq)--> P
        P: answer in cache?  yes -> ticket resolves at once                            R-AI-02
           estimate tokens; reserve money in the same transaction as the job claim     R-SCL-03
           over a cap? -> Refused -> S writes decision(refused); the child is bred without AI   R-AI-01
           else call the provider (the only socket, the only key)
   S does not wait. Season n goes on with the children it has.                          R-AI-03

 later, whenever the answer lands:
   P: store the answer blob, then the ai_calls row (first write wins)                  R-DET-05
      settle the reserved money to the real cost

 season m > n, start:
   S: answers stored before the cut-off join now -> decision(ai ok, joined_season = m)
      answers that failed or timed out            -> decision(failed | late)
   season m, birth: the answer is source text for a code gene -> grow -> build sandbox -> gates as any child
```

On replay the proposer port is swapped for one that reads the `ai_calls` and decision rows. The provider is never
reached (§7.4).

### 5.6 Shadow, approval and rollback (Later)

```
 app + runtime                         engine                                  owner
 -------------                         ------                                  -----
 answer the real request with the
 live fossil (the user never waits)
 sample + redact a copy ----------->  S: store as inputs (real, with end date)
                                      W: run the proposed fossil on the copies         R-SEA-11
                                         (same sandbox, same format as replay, R-SEC-06)
                                      S: after the shadow period, build the diff:
                                         answers changed, 5 biggest, thrive lines,
                                         pains, cost                                    R-SEA-12
                                      inbox: "fossil X is ready" ------------------->  reads `sporo diff`
                                                                                       playtests
                                                              <----------------------  sporo approve X
                                                                                       signs (bundle hash, env,
                                                                                       seq n, valid-until)
                                                                                       on the owner's device
                                      deployments row (seq n)                           R-IFC-08
 new approval file appears  <-------- published next to the fossil
 verify owner's signature,
 seq n > current, not expired
 load X; keep the old one as previous

 rollback = the same flow from "sporo approve", pointing at the old fossil with seq n+1.
```

The engine never holds the owner's key. The approval is made on the owner's side of B1 and only *recorded* by the
engine.

### 5.7 Runtime fallback (Later)

```
 rt.plan(request)
   runtime hooks, in fixed order: immune checks the input; niches picks the niche's fossil
   build the senses (frozen snapshot, or live parts per senses_mode)
   run the live fossil in the embedded sandbox
     ok            -> answer; log call (input and senses bytes, redacted, with end date)   R-IFC-06
     err/trap/fuel -> run the previous fossil -> ok? answer + log "fell back to previous"
                        else -> the baseline  -> answer + log "fell back to baseline"      R-IFC-05
   outcomes later: rt.report_outcome(call_id, outcome) -> outcome feed -> engine, next cut-off
```

The baseline in the app is the owner's ordinary code, registered with the runtime at start. The chain is fixed at
three links, so the runtime's worst-case cost per call is known.

---

## 7. Determinism architecture

### 7.1 From one seed to every stream

One module in the core owns derivation. Nothing else builds a generator.

```
 project_seed  (the setup file, [run])
  |
  +-- season_seed(n) = derive("season", project_seed, n)                     R-DET-02
  |     |
  |     +-- stream("parents",  niche, child)      which parents
  |     +-- stream("mix",      niche, child)      which genes from which parent
  |     +-- stream("mutate",   niche, child)      which genes change, by how much
  |     +-- stream("fresh",    niche, child)      a child straight from the seed
  |     +-- stream("ai-sample",niche, child)      the sample number of an AI request
  |     +-- stream("archive",  niche, -)          any random choice inside the archive
  |     +-- stream("organ:<name>", niche | -, -)  one per organ that needs luck
  |     +-- senses.seed                           the only luck a candidate sees (R-CORE-03)
  |
  +-- stream("promotion", niche, attempt)         a bootstrap's resampling (R-M0-11)
  +-- stream("habitat-check", -, -)               which cases are run twice (R-CORE-16)

 input seeds: each saved input carries its own. The season seed never reaches the simulator (R-CORE-15).
 input generation: a generator's own seed, recorded with the input set.
```

Properties the module guarantees, each with a test (§13):

- **Logical indices only.** A stream's key is (purpose, niche, child number). Never a job's finishing order.
- **Independence.** Adding a purpose, a niche or a child changes no other stream (AC-DET-02).
- **A closed list of purposes.** A purpose is an enum value in the core. A new organ adds a value; it cannot reuse
  one.
- **One versioned encoding.** `derive` and `stream` call `hash_tuple` (§3.3). The byte layout and the generator are
  fixed for MVP 0 by D-34 (`mvp0/30` R-M0-16) and free for the engine (D-25). The engine records a `derivation` version
  on the season row and in the fossil's pins, so the layout can be fixed once, and changed later without breaking old
  replays.
- **Streams are values.** A `Stream` is passed down by the caller. An organ's `vary` receives one; it cannot make
  one (L-2).

### 7.2 Where impurity is allowed

A result is *pure* if it is a function of stored bytes. Everything else is on this list. Each entry is stored before
it is used, and replay reads the stored fact instead of meeting the world again (R-DET-04).

| Impure fact | Where it enters | Recorded as | Replay does |
|---|---|---|---|
| An AI answer's text | proposer | answer blob + `ai_calls` row, first write wins (R-DET-05) | reads the blob |
| AI refused, failed or late; the season an answer joined | scheduler, at the cut-off | decision row | reads the row |
| A run stopped by the wall clock or a host out-of-memory | worker | decision row (infra retry); never a score (R-DET-06) | skips it; uses the stored good run |
| Outcomes and rumors arriving before a cut-off | outcome feed | input rows + the season's senses snapshot (R-SEA-02) | reads the snapshot |
| The owner's acts: confirming a pain, answering the inbox, approving | CLI | pains, events, deployments rows | reads the rows |
| The result of an owner-process simulator (D-29) | habitat adapter | case result blob under `result_key` | reads the blob; may also re-run and *check* (§7.4) |
| Which worker ran a job, how long it took | queue | events and metrics only | ignores it |
| Build output bytes of the code road | build worker | the WASM blob under `build_key` | reads the blob (R-DET-12) |

Rule of thumb for a new feature: if it reads something that is not in a store, it needs a row in this table and a
decision kind before it is built.

### 7.3 Canonical serialization

- All hashed bytes come from the three encodings of §3.3.
- Outputs are made canonical by the engine from the typed value, never by the candidate (R-IFC-02).
- Genes hold floats as exact bits (R-IFC-03). Scores are computed with pinned math and stored as exact bits plus a
  printed form; only the bits are compared.
- Collections that are hashed are sorted by a stated key. Maps are ordered maps.
- Files that people commit (fossils) are written in a fixed key order with one number format, so the same value is
  the same bytes (R-IFC-07).
- Every canonical form has golden files in the repo. A change to any of them fails a test (FF-7).

### 7.4 The replay engine

Replay is not a second engine. It is the same season driver wired to different ports (ARCH-9).

| Port | Live wiring | Replay wiring |
|---|---|---|
| `Proposer` | calls the provider | reads `ai_calls` and decisions; a missing answer is an error, never a call |
| `Grower` | builds or reuses | returns the stored body; never builds (R-DET-12) |
| `Runner` | runs in the sandbox | *verify*: runs and compares with the stored output hash; or *trust*: returns the stored row |
| `Simulator` | calls the simulator | sandboxed simulator: verify or trust, as the runner. Owner-process simulator: trust by default, verify on request, and a difference is reported as "the simulator changed", not as an engine fault |
| `JobQueue` | any | in memory, in logical order |
| `DecisionLog` | appends | read-only; an attempt to append is a replay failure |
| `MetaStore`, `BlobStore` | read and write | read; writes go to a scratch store and are compared with the originals |

Three levels, cheapest first:

| Level | Does | Proves |
|---|---|---|
| 0, audit | walks from a fossil or a season to every blob it names and re-hashes them | nothing was lost or altered |
| 1, re-score | runs the judge library on stored outputs | the same winners from the same outputs (promise 1 of `engine/24` §1) |
| 2, re-run | runs bodies again in the sandbox | the same outputs from the same bytes (promise 2) |

`sporo replay` stops at the first difference and names it: the season, the step, the niche, the child, the input.
`sporo debug` is level 2 for one candidate on one input, with a backtrace and a fuel profile (R-ARC-07).

### 7.5 Replay across versions

Three things can change under an old fossil: the sandbox runtime, the engine's own math, and a stored format.

| What changes | Pinned where | How an old fossil keeps replaying |
|---|---|---|
| Wasmtime version | the fossil's `[sandbox]` pins; part of every `run_key` | before an upgrade, every live fossil's saved calls and every fossil in the corpus are re-run; the switch happens only if all outputs are equal (R-DET-13, FF-8) |
| Sandbox settings | `settings_hash` in the pins and the `run_key` | the settings are data. The runner applies the pinned ones, not the current defaults |
| Score math, tie rules | `judge_version` in the `score_key` | a version is never edited after release; a change is a new version next to the old one |
| Seed derivation | `derivation` version on the season and in the pins | the same: versions live side by side |
| Organ state layout | a format version in each state blob | an organ reads every old version of its own state (§6.1) |
| File and table formats | a format version in each (§8.2) | readers accept every released version; writers write the current one |

The promise is kept small (P-4):

- **A fossil's runs** (level 2) replay on any later engine version. This is the compatibility promise, guarded by the
  corpus of old fossils (FF-8).
- **A fossil's scores** (level 1) replay as long as its `judge_version` is still compiled in. Dropping an old version
  needs the corpus to hold no fossil that pins it, or an RFC.
- **A whole season's search** replays with the engine version that ran it. Across versions it is expected and
  checked, not promised, because breeding code changes more often than scoring code (D-24).
