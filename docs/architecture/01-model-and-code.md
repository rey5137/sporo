# Architecture 01 — Domain Model and Code Structure

**Covers:** §3 the core types, their identities and their state machines; §4 the crate layout, the dependency
direction, the layering rules and how MVP 0 maps onto the same ideas.
**Index:** [`ARCHITECTURE.md`](ARCHITECTURE.md). Non-normative: rules live in `docs/spec/`.

---

## 3. Domain model

### 3.1 The types and how they relate

```
 Setup file --front-end--> PLAN (IR) ------------------------------------------+
                            |  body plan      |  score plan     |  search plan  |
                            v                 v                 v               |
   TEMPLATE + MANIFEST   HABITAT            GATES, MEASURES   BREED, NICHES,    |
        |                types, limits,     THRIVE LINES,     ORGANS, RUN       |
        |                simulator ref,     BASELINE REF,                       |
        |                input sets         PROMOTION POLICY                    |
        |                    |                                                  |
        |   GENOME ----------+                                                  |
        |   (genes)          |                                                  |
        +---grow---> BODY    |                                                  |
                      |      v                                                  |
   CANDIDATE = (genome, body, season, niche, child no, parents)                 |
        |                                                                       |
        |  for each INPUT of the frozen INPUT SET, with the SENSES snapshot     |
        v                                                                       |
       RUN (body on one input) --> OUTPUT --simulator--> CASE RESULT            |
        |                                                   |                   |
        +--------------------- measures over results -------+                   |
                                   |                                            |
                             SCORECARD = gate results + score vector            |
                                   |          (each line divided by BASELINE)   |
                                   v                                            |
        NICHE ARCHIVE keeps ELITES (top K per niche) ---> next SEASON's parents |
                                   |                                            |
                                   | promotion test (judge, private)            |
                                   v                                            |
                                FOSSIL (frozen winner, replays)                 |
                                   |                                            |
                                APPROVAL (owner's signed yes, Later) -----------+

 Beside the main line:  ORGAN STATE (one niches blob per season in format 1)
                        DECISION (one impure fact, written before use)
                        JOB (one unit of work, with an attempt number)
```

| Type | What it is | Made by | Spec |
|---|---|---|---|
| **Plan** | the checked, canonical form of one setup file. Three parts: the *body plan* (habitat types, template, gene schema), the *score plan* (gates, `thrive` lines, weights, baseline, promotion policy) and the *search plan* (population, `breed`, niches, organs, run mode, project seed) | a front-end plus the checker | `engine/21` plans, R-LANG-07 |
| **Habitat** | the input and output types, the limits, the simulator reference, the measures and the saved input sets. A part of the plan, not a separate file | the owner | `concept/10` §6 |
| **Template + manifest** | a WASM component and the list of genes, rule table, helper slots and body libraries it has | a template author | `engine/20` §2 |
| **Gene, genome** | one value the search may change; the sorted set of them | seed, breed, AI, sleep | R-IFC-03 |
| **Body** | what `grow` makes from a template and a genome. An opaque reference in the engine | grow | R-CORE-02 |
| **Candidate** | genome + body at one logical place: season, niche, child number, with its parents | birth | R-CORE-01, R-ORG-08 |
| **Input, input set** | one saved case with its own seed and its split; a frozen, sorted set of them | the owner or a generator | R-CORE-15, R-STO-06 |
| **Senses snapshot** | the frozen bytes every candidate of a season sees | senses organs at season start | R-SEA-02, INV-5 |
| **Run** | one body on one input with one senses snapshot under one sandbox setting | a worker | R-STO-02 |
| **Case result** | the simulator's raw result for one output on one input. Equal to the output when the habitat has no simulator | the habitat adapter | R-CORE-14 |
| **Gate** | a pass or fail check over a candidate's runs | the plan, organs | INV-3 |
| **Measure** | a named function from a set of case results to one number | the owner | R-CORE-17 |
| **Baseline** | the ordinary way, as a pseudo-candidate: a fixed output source that goes through the same simulator and measures | the owner | P-3 |
| **Scorecard** | gate results, raw measures, normalized score vector, the keys it was computed from | the judge | R-SEA-06 |
| **Niche, archive, elite** | a kind of good answer; the best few of each; one place in that list | the archive | R-ORG-11 |
| **Season** | one test round; a row that moves through fixed states | the scheduler | R-SEA-01 |
| **Organ state** | versioned niche archives referenced directly by `organ_state_hash` in format 1 | niche update (D-73) | R-ARC-06 |
| **Decision** | one fact that is not a pure function of stored inputs | whoever met it | R-DET-04 |
| **Job** | one unit of work with a hash key and an attempt number | the scheduler | R-SCL-01 |
| **Fossil** | a frozen winner and everything needed to replay it | the judge's pass | R-IFC-07 |
| **Approval** | the owner's signed yes for one bundle in one environment | the owner | R-IFC-08 |

Two design points in this table go beyond the spec's wording and are raised as proposals:

- **The run and the case result are two records.** The body's run is keyed exactly as R-STO-02 says. The simulator's
  result gets its own key that includes the simulator's identity. This is what lets every simulator adapter fit (D-29)
  (ARCH-4, §6.3, D-21).
- **The baseline is a pseudo-candidate.** It has no genome and no body, only an output source. Everything after
  "output" is the same code path as a candidate, so a paired comparison is like with like by construction.

### 3.2 Identities

Everything is named by a hash of exactly what decides it (INV-8, R-STO-02). A logical id is used only where two
equal values must stay distinct (two children with the same genes).

| Thing | Name | Made from |
|---|---|---|
| Plan | `plan_hash` | canonical plan bytes, `body_plan_hash`, `score_plan_hash` and `baseline_document_hash` for the encoded baseline blob |
| Template | `template_hash` | the component's bytes; the manifest hashes separately |
| Genome | `genome_hash` | canonical genes only |
| Source of a code gene | `source_hash` | the source text bytes |
| Build | `build_key` | source, compiler, flags (R-ARC-03) |
| Body | `body_hash` | everything that decides behaviour: template, genes as data, filled slots (D-22) |
| Input | `input_hash` | canonical input bytes, including its own seed |
| Input set | `inputset_hash` | the sorted list of input hashes |
| Senses snapshot | `senses_hash` | canonical senses bytes |
| Sandbox settings | `settings_hash` | the settings of R-DET-07 |
| Run | `run_key` | R-STO-02 |
| Case result | `result_key` | output hash, case hash, simulator identity and settings (D-21) |
| Scorecard | `score_key` | run set hash, judge version, `score_plan_hash` (R-STO-02) |
| Organ state | `state_hash` | SHA-256 of the canonical `niches` blob, including organ name and format version (D-73) |
| AI call | `prompt_hash` + sample number | prompt, model, settings (R-AI-02) |
| Job | `job_key` | job kind, season, the hash of its subject |
| Season | (`project`, `season_no`) | logical; its seed follows R-DET-02 |
| Candidate | `cand_id` | logical: season, niche, child number. Never a counter, never a time |
| Fossil | `fossil_id`, `bundle_hash` | logical values and a hash (R-IFC-07); the bundle's canonical bytes |
| Approval | (`env`, `seq`) | the signed tuple of R-IFC-08 |

### 3.3 Canonical bytes

Three encodings, each owned by one module of the core (§4.1). No other code builds bytes that are hashed.

| Encoding | Used for | Shape |
|---|---|---|
| **Canonical JSON** | values people may read: plans, genomes, outputs, scorecards, organ state | RFC 8785; no NaN or infinity; floats held as exact bits where the value is a gene (R-IFC-02, R-IFC-03, R-DET-09) |
| **Hash tuple** | every derived key and seed: `run_key`, `season_seed`, a stream's key | one function `hash_tuple(tag, fields)`: a tag that separates domains, then the fields. D-62 fixes the byte layout for derivation version 1 (§7.1) |
| **Raw bytes** | blobs that already have one true form: a WASM file, source text, a signature | hashed as they are |

A value is hashed once, where it is made. Other code passes the typed hash around (`Hash<Genome>`, `Hash<Input>`),
so the compiler refuses a genome hash where an input hash is wanted.

### 3.4 State machines

Rows are never edited except status fields (R-STO-01). So each machine below is either a status field that only
moves forward, or a state that is *derived* from which rows exist.

**Season** (a status field; one step forward by compare-and-set, R-SEA-01):

```
 planned -> started -> born -> grown -> tested -> scored -> observed -> [slept] -> [proposing] -> closed
            |          |       |        |         |         |           MVP 3      on schedule
            R-SEA-02   -03     -04      -05       -06       -07         -08        -09
```

Only explicit run abandonment moves all open seasons to Abandoned. Both Closed and Abandoned are terminal (D-75).

Each arrow is a pure function: (season row, facts in the stores) → (next state, jobs to add). A crash before the
arrow is taken means the function runs again and finds its finished jobs by key (ARCH-3). `sporo step` (R-LRN-06) is
this same function called once.

**Job** (a status field plus an attempt number):

```
 queued --claim (attempt+1, lease)--> claimed --finish (same attempt)--> done(result_hash)
   ^                                     |  \--candidate's fault--> done(gate failure)   R-IFC-04
   +------ lease ran out ----------------+   \--infra error, tries < 3--> queued          R-DET-06
                                              \--infra error, tries = 3--> failed (decision row)
```

A driver error releases the claim. Resuming a failed job requeues it with its attempt number intact.
A finish with an old attempt number is refused (R-SCL-01). A result is insert-if-missing (R-SCL-02).

**Candidate** (derived; the candidates table holds the family tree only):

```
 born --grow--> built ---------> stage A -> stage B -> [stage C] -> survivor -> scored -> elite | not kept
        \--> build failed (out)     \          \           \                               |
                                     +----------+-----------+--> gate failed (out, INV-3)   +--> proposed
```

"Out" is a fact, not a low score. The type system keeps it that way: ranking takes `Survivor`, and only the gate
check can make one (§4.3, L-9).

**Fossil** (a status field on the fossils row; approvals are separate rows):

```
 MVP 1:   proposed --a person commits the file--> kept
 Later:   proposed --> in shadow --> approved (seq n) = live --> previous (fallback) --> retired
              \            \--> rejected                              ^
               \--> rejected                                          +-- a rollback is a new approval (seq n+1)
```

Only one proposal per niche is in shadow at a time (R-SEA-09). "Live" is never a database flag: it is whatever the
highest valid approval points to (D-3).

---

## 4. Code structure

### 4.1 The workspace

The engine lives in one Cargo workspace under `engine/` (R-REL-01). In MVP 1, `sporo` runs a pool of worker
threads and spawns `sporo-judge-runner` as a separate binary (D-59). The worker binary comes in stage 2.
The driver owns all claims, storage and logging. Workers receive loaded jobs through the core pool port
and return batches and outcomes to the driver (D-75).
Crates are grouped in four rings. A crate may depend only on crates in its own ring's allowed list
or further in.

```
                      +--------------------------------------------------+
  ring 4  binaries    | sporo (CLI)  sporo-worker  sporo-judge-runner    |
  (composition)       | sporo-proposerd  sporo-signerd                   |
                      +---------------------+----------------------------+
                                            | wires
                      +---------------------v----------------------------+
  ring 3  adapters    | store-sqlite  store-fs  queue-mem  sandbox       |
  (all the I/O)       | habitat  grow  proposer  signer                  |
                      | later: store-pg  store-s3  queue-pg              |
                      +---------------------+----------------------------+
                                            | implements ports of
                      +---------------------v----------------------------+
  ring 2  application | engine (season driver, job planner, replay)      |
  (pure decisions)    | judge (gates, scores, paired tests)              |
                      | organs   plan (front-ends, checker)              |
                      +---------------------+----------------------------+
                                            | uses
                      +---------------------v----------------------------+
  ring 1  core        | core: types, canonical bytes, hashes, streams,   |
  (pure, no I/O)      |       plan IR, state machines, ports (traits)    |
                      +--------------------------------------------------+

  beside the rings:   body-sdk (guest side, compiled to WASM)   runtime (Later, in the owner's app)
                      conformance (test kits for every port)
```

| Crate | Ring | Holds | May depend on | First MVP |
|---|---|---|---|---|
| `sporo-core` | 1 | domain types and typed hashes; canonical JSON and `hash_tuple`; seed and stream derivation; the plan IR; gene model; the season, job and fossil transition functions; the fossil and bundle formats (D-80, D-81); the port traits (`MetaStore`, `BlobStore`, `DecisionLog`, `JobQueue`, `Progress`, `Pool`, `Runner`, `Simulator`, `Grower`, `Proposer`, `Signer`); the `Organ`, `Gate`, `Archive` traits; format version types | no workspace crate; a short allowlist of pure libraries | 1 |
| `sporo-plan` | 2 | the TOML front end, the language Level 1 module, the checker (manifest, baseline, learner level from MVP 3), error codes and `explain` texts, `plan show`, `plan wit` | core | 1 |
| `sporo-organs` | 2 | seed, population, breed and niche archives (D-73) | core | 1 |
| `sporo-judge` | 2 | gate evaluation, measure aggregation, normalization, ranking and ties, the paired tests, the promotion ledger logic | core | 1 |
| `sporo-engine` | 2 | the season driver, job loading and batch commits, the job planner, birth and archive orchestration, the result checker, the replay driver, a passed run's fossil and the check of one, the data behind `why`, `diff`, `debug` | core, plan, organs, judge | 1 |
| `sporo-store-sqlite`, `sporo-store-fs` | 3 | `MetaStore` + `DecisionLog` on SQLite, promotion claims; `BlobStore` on a folder, the vault; migrations | core, promotion-cap | 1 |
| `sporo-promotion-cap` | 3 | the `PromotionCap` type, needed to read a promotion row or the vault (D-79) | nothing | 1 |
| `sporo-queue-mem` | 3 | `JobQueue` in memory | core | 1 |
| `sporo-sandbox` | 3 | `Runner` on Wasmtime; the settings of R-DET-07; the import check of R-DET-08; the host side of the trace | core | 1 |
| `sporo-habitat` | 3 | `Simulator` adapters (§6.3) and the determinism check of R-CORE-16 | core, sandbox | 1 |
| `sporo-grow` | 3 | template loading and manifest reading; the parameter road; from MVP 2 the client of the build worker | core, sandbox | 1 |
| `sporo-proposer` | 3 | `Proposer`: prompt building, the provider client, the cache, budget reservation | core | 2 |
| `sporo-signer` | 3 | `Signer`: minisign over a bundle hash | core | Later |
| `sporo-body-sdk` | guest | what a template author links: typed genes, the rule table, trace calls into the host | nothing in the workspace | 1 |
| `sporo-runtime` | app | verify, load, run, fall back, runtime hooks, call log | core, organs, sandbox | Later |
| `sporo-conformance` | test | one reusable suite per port (§6) | core | 1 |
| `sporo` (CLI) | 4 | argument parsing, clock and pool wiring, report printing | anything | 1 |
| `sporo-worker` | 4 | scoped threads and batch delivery | core | 1 (thread pool), stage 2 (separate process) |
| `sporo-judge-runner` | 4 | the private runner; the only holder of the promotion capability | core, judge, habitat, both store crates, promotion-cap | 1 (spawned binary) |
| `sporo-proposerd`, `sporo-signerd` | 4 | single-purpose processes | core + their one adapter | 2, Later |

Why these lines:

- **A pure core.** Determinism is the product (INV-1). The cheapest way to keep clocks, global generators and
  unordered listings out of results is to make them impossible to reach from the code that decides results (ARCH-1).
- **Ports live in the core, adapters outside.** The engine decides; adapters do. A new store, queue, runner or AI
  provider is a new ring-3 crate and a line of wiring. No ring-2 crate changes (§6).
- **Organs see only the core.** An organ cannot call a candidate, open a store or read a clock, because nothing it
  can import does those things (INV-7, R-ARC-06).
- **The judge's library is pure; its runner is a separate binary.** Scoring is the same code on train and promotion
  data. Only *access* to promotion data is walled (§9.2).
- **The sandbox is one crate.** Wasmtime, its settings and its unsafe edges (R-SEC-03) sit in one place that can be
  audited and upgraded behind R-DET-13.
- **Binaries are thin.** Each links only what its job needs, so "the worker has no database password" and "the AI
  key lives only in the proposer" are facts about link lines, not promises (§9).

### 4.2 What may not exist in ring 1 and 2

No file, network, process, thread, environment or time call. No random source except a `Stream` passed in. No
`HashMap` or `HashSet` whose order reaches a result (use ordered maps, or sort before use). No floating-point math
from the platform's libm in anything that reaches a result (R-DET-10). Async is allowed only in ring 3 and 4.

### 4.3 Layering rules as checkable constraints

Each rule is checked by a test in CI (§13, FF-1 and FF-2). The binding statement behind them is R-ARC-09.

| # | Rule | Checked by |
|---|---|---|
| L-1 | `sporo-core` depends on no workspace crate and only on allowlisted pure libraries: `serde`, `serde_json`, `sha2` and the pinned `toml` parser without its writer, for the fossil reader (D-80) | dependency-graph test |
| L-2 | Rings 1 and 2 never name a forbidden API (§4.2) | a deny-list lint on those crates |
| L-3 | `sporo-organs`, `sporo-plan` and `sporo-judge` depend on `sporo-core` only | dependency-graph test |
| L-4 | A ring-3 crate depends on the core, never on `sporo-engine` and never on another adapter. The two store crates may also use `sporo-promotion-cap`. Both `sporo-habitat` and `sporo-grow` may use `sporo-sandbox` for guest execution | dependency-graph test |
| L-5 | Only `sporo-sandbox` and `sporo-runtime` link Wasmtime | dependency-graph test |
| L-6 | Only store adapters link a database or object-store driver | dependency-graph test |
| L-7 | Only `sporo-proposer` links a network client. No other crate in the workspace can open a socket before stage 3 | dependency-graph test |
| L-8 | Only `sporo-signer` links signing with a secret key. The CLI and the runtime link verification only | dependency-graph test |
| L-9 | `PromotionCap` is built only in `sporo-judge-runner`. Only the runner and the two store crates depend on its crate, in any kind of edge. The stores take it by reference and never build or re-export it. The shared blob folder refuses to open the vault. No crate depends on the runner, and the runner never depends on the engine. No other crate can ask a store for a promotion input (ARCH-5, D-79) | compile-fail test + dependency-graph test + source scan |
| L-10 | Ranking functions take `Survivor`, a type only the gate check returns (INV-3) | compile-fail test |
| L-11 | Only ring-4 crates wire adapters to ports. No adapter or thread pool implementation is named in ring 2 | dependency-graph test |
| L-12 | `sporo-runtime` does not depend on `sporo-engine`, a store adapter, the proposer or the signer | dependency-graph test |
| L-13 | Nothing under `mvp0/` is imported by, or imports, the engine | repo layout test |

### 4.4 How MVP 0 maps onto the same ideas

MVP 0 is one Python package with one process and no stores (`mvp0/30`). It builds none of the machinery above. The
table shows where each of its modules lands later, so a lesson learned in Python has an address in Rust.

| MVP 0 (`mvp0/sporo0/`) | Concept | MVP 1 home | What carries over | What does not |
|---|---|---|---|---|
| `config.py` | setup file → frozen plan | `sporo-plan` → plan IR | the accepted keys; refusing unknown keys (R-LANG-04) | dataclasses; no line numbers |
| `sim.py` | the simulator of a habitat | the owner's side of `Simulator` (§6.3) | one call, one case, its own seed (R-M0-10 → R-CORE-14..16) | the built-in game |
| `body.py` | genes → body, `plan(input, senses)` | a template + `sporo-grow` | "the body is steered only by genes, input and senses" | a Python function; no grow step |
| the input generator and two loaders | input sets and the split | `BlobStore` inputs + `PromotionCap` | the wall as a thing code cannot do, not a habit (AC-M0-05, AC-M0-16) | folders as the wall |
| `judge.py` | gates, measures, normalization, paired test | `sporo-judge` | the formula and the test as the decisions settle them (D-32, D-35) | one process |
| `search.py` | season loop, streams, breed, archive | `sporo-engine` + `breed` in `sporo-organs` + `Archive` | the derivation tree (§7.1); logical indices; per-niche independence (AC-M0-09) | pyribs; an in-memory loop |
| `fossil.py` | the fossil file | the fossil format in `sporo-core` | fixed key order; ids from logical values; no time, host or path (R-M0-08) | everything inline in one file |
| `cli.py` | `run`, `why`, `diff` | `sporo` | the commands and what they answer | — |
| `tests/` | AC-M0-01..22 | the fitness functions of §13 | twice-equal in separate processes; the wall test; no loosening (R-QA-02..05) | — |

What MVP 0 teaches the engine, in order of weight: whether the search wins at all (D-14); the answers to Q-10, Q-15,
Q-16 and Q-17, which become configuration of §6 seams rather than engine code; and how slow a simulator can be before
a season is too small (`concept/10` §6).
