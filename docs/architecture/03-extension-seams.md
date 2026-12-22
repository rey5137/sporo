# Architecture 03 — Extension Seams

**Covers:** §6 the places where Sporo is meant to change: organs and the seven plug points, body templates and the
two roads of `grow`, habitat and simulator adapters, stores, the job queue, the proposer, the language front-end, the
runtime bindings, and the judge's policies. For each: the interface, what may vary, what must not, and how a new
implementation is tested.
**Index:** [`ARCHITECTURE.md`](ARCHITECTURE.md). Non-normative: rules live in `docs/spec/`. Trait sketches extend
`engine/22` §2 and are not final code.

---

## 6. Extension seams

A seam is a trait in the core with more than one planned implementation, plus a conformance suite that every
implementation must pass. Adding an implementation is a new ring-3 crate (or an organ module) and one line of wiring.
If a feature needs a change to a ring-1 or ring-2 crate that is not "add a variant" or "add a defaulted method", the
seam was wrong, and that is an architecture change to discuss, not a patch.

| # | Seam | Trait(s) | First form | Later forms | Absorbs |
|---|---|---|---|---|---|
| S-1 | Organs | `Organ`, `Gate`, `RuntimeHook` | `seed`/`grow`, `thrive`, `population`, `breed`, `niches` archive | `pain`, `temperature`, `sleep`, then the six Later organs | every organ of `concept/11` |
| S-2 | Body and grow | `Grower`, the manifest, the body world (WIT) | the number-tuning template, parameter road (D-17) | owner templates, the code road, Python bodies | Q-3, Q-5, Q-9 |
| S-3 | Habitat | `Simulator`, `MeasureSet` | `ProcessSimulator`, `IdentitySimulator` (D-29) | `WasmSimulator`, more SDKs | Q-1, Q-2 |
| S-4 | Stores | `MetaStore`, `BlobStore`, `DecisionLog` | SQLite, a folder | Postgres, S3-compatible | Q-8 (end dates) |
| S-5 | Job queue | `JobQueue` | memory | Postgres | Q-12 |
| S-6 | Proposer | `Proposer`, `Provider` | one AI provider | many; a batch API | Q-6 |
| S-7 | Front-end | text → plan IR | TOML | the setup language, Levels 1 to 4 | Q-4, Q-11 |
| S-8 | Runtime binding | the runtime's C-shaped surface | Rust | Python | — |
| S-9 | Judge policies | `ScoreFormula`, `NicheScheme` + `Archive`, `PairedTest` | as MVP 0's decisions settle | other formulas, schemes and tests | Q-10, Q-15, Q-16, Q-17 |

### 6.1 S-1: organs and the seven plug points

MVP 1 calls pure functions for variation and archive updates (D-73). The judge scores survivors and
`sporo-grow` builds bodies. The trait and registry below arrive with the first organ that needs them.

**Interface.** The `Organ` trait of `engine/22` §2, with one method per engine-side plug point. Each method has a
default that does nothing, so an organ implements only what `plug_points()` declares.

```rust
trait Organ {
    fn name(&self) -> OrganName;                 // also the stream purpose "organ:<name>"
    fn plug_points(&self) -> PlugPoints;         // checked against concept/11 §1 at start
    fn state_version(&self) -> u16;              // format of this organ's state blob
    fn migrate(&self, old: &[u8], from: u16) -> OrganState;                           // old blob -> current
    fn senses(&self, st: &OrganState, s: &SeasonCtx) -> Option<SensesPart>;           // senses provider
    fn gates(&self, st: &OrganState) -> Vec<Box<dyn Gate>>;                           // gate
    fn policy(&self, st: &OrganState, plan: &mut SeasonPlan);                         // policy
    fn vary(&self, st: &OrganState, parents: &[Genome], rng: &mut Stream) -> Vec<Genome>;   // variation
    fn observe(&self, old: &OrganState, r: &SeasonResults) -> OrganState;             // pure; includes the outcome feed
}
trait RuntimeHook {                              // runs in the owner's app, next to the live fossil (Later)
    fn before_call(&self, input: &[u8], senses: &mut SensesBuilder) -> HookVerdict;   // pass | route(niche) | quarantine
}
```

How the seven plug points map:

| Plug point (R-ARC-05) | Where it lives | Runs in | Called at |
|---|---|---|---|
| Body library | guest code in `sporo-body-sdk`, listed in a template's manifest | the candidate's sandbox | every run |
| Senses provider | `Organ::senses` | scheduler | season start (R-SEA-02) |
| Gate | `Organ::gates` → `Gate::check` | worker and judge | staged tests |
| Policy | `Organ::policy` edits a typed `SeasonPlan` | scheduler | season start |
| Variation | `Organ::vary` | scheduler | birth |
| Outcome feed | outcomes are part of `SeasonResults`, read by `Organ::observe` | scheduler | observe (R-SEA-07) |
| Runtime hook | `RuntimeHook` | the runtime | every live call |

**What may vary:** the organ's state, its math, which plug points it uses, its setup keys (checked by the front-end
against the organ's own key schema).

**What must not:**

- An organ never sees a body, a runner, a store or a clock. Its only inputs are its state, the season context, the
  season results and a stream (INV-7, L-3).
- `observe` is pure and its state is always a saved blob (R-ARC-06). New state is used next season only (R-SEA-07).
- `policy` may change only the fields `SeasonPlan` has: CPU shares, change size, what is kept. It cannot touch the
  score plan's gates or the promotion policy.
- Organs run in a fixed order: the order of the static registry, which is the order of `concept/11` §1. Two organs
  editing the same policy field is refused at start unless the field declares how it combines.
- A senses part is bytes with the organ's name and a version. The candidate sees only the snapshot (INV-5).

**Adding an organ:** one module in `sporo-organs`; one registry line; one stream purpose; setup keys in the
front-end; its rules already exist in `concept/11`. Only `niches` has state in MVP 1. In format 1 the season's
`organ_state_hash` points directly to the `niches` blob by SHA-256. Adding a second stateful organ requires a
format change to introduce a map of state hashes (D-73).

**Conformance suite (`organ_suite`):** `observe` twice gives the same blob; `observe` gives the same blob in two
processes; every old state version migrates; the organ uses no plug point it did not declare; with the organ's keys
absent it changes nothing (a season with and without the organ compiled in is byte-identical); streams of other
organs and niches are unchanged when it is switched on.

### 6.2 S-2: body templates and the two roads of grow

**Interface.** Three pieces:

1. **The body world.** A WIT world made from the habitat by `sporo plan wit` (R-IFC-01). It is the only thing the
   engine calls on a body.
2. **The manifest.** A canonical file next to the component: manifest format version, the genes it reads (name, kind,
   range), the rule table, helper slots with their WIT shapes, the body libraries it uses, and the body-world version
   it was built for (R-ARC-04, R-LANG-02).
3. **`Grower`.** `grow(template, genome) -> BodyRef` (`engine/22` §2). `BodyRef` is opaque to everything but the
   runner.

```
 parameter road (MVP 1, R-ARC-02)                 code road (MVP 2, R-ARC-03)
 genome --check against manifest--> BodyRef       code gene source --build_key known?--> reuse
   (template + genes as data; no compiler)          | no
                                                    v
                                                  build worker (microVM, pinned toolchain, vendored libs)
                                                    -> helper component -> filled into the slot -> BodyRef
```

**What may vary:** the template (the ready number-tuning one of D-17, example templates, an owner's own); the gene
kinds a manifest uses; the guest language of a helper (Rust first, Python later behind D-9); how small a template can
be (Q-5); the math of `grow` rules (Q-3).

**What must not:**

- `grow` is the only way from genes to a body (R-CORE-02, R-ORG-01).
- The trace is recorded by the host side of the template, with rule ids from gene paths (R-ARC-04).
- A body imports only the fixed set (R-DET-08). The import check runs on every `BodyRef` before its first run.
- `body_hash` covers everything that decides behaviour. Two bodies with one hash behave the same.
- A code-road build is keyed by source, compiler and flags, and its output is stored; replay never builds.

**The number-tuning template (D-17).** For a balance problem the body is nearly an identity: its output is "the
game's numbers with the genes applied". The owner writes no template. The manifest's gene list is filled from the
setup file's `[seed]` table, which is why the checker and the manifest share one gene schema type in the core.

**Python candidates (Later).** A second guest toolchain behind `Grower`, with the WASI-Virt layer of D-9 as part of
the pinned toolchain id. The runner, the import check and the body world do not change. Whether such builds are
reproducible (Q-9) does not matter to replay, because replay uses the stored component.

**Conformance suite (`template_suite`, also what `sporo template test` runs):** the manifest matches the component's
exports; every declared gene changes the output for some input, or is reported unused; the same call twice gives the
same canonical output and the same trace; the import check passes; fuel use is the same twice; a genome outside the
ranges is refused before any run.

### 6.3 S-3: habitat and simulator adapters

This is the seam audience 1 touches first (P-8). D-29 settles Q-18: from MVP 1 the simulator is the owner's own process
(`ProcessSimulator`, R-CORE-18..21). The other adapters stay behind the same port for later.

**Interface.** The shape of `concept/10` §6, as a port:

```rust
trait Simulator {
    fn identity(&self) -> SimId;        // what decides its results: a hash of its code, or a declared version
    fn guarantee(&self) -> Guarantee;   // Enforced (sandboxed) | Checked (only R-CORE-16 stands behind it)
    fn simulate(&self, tuned: &CanonBytes, input: &CanonBytes, seed: u64) -> Result<CanonBytes, SimError>;
}
trait MeasureSet {                      // loaded candidate and table (R-CORE-17, D-72)
    type Error;
    fn check(&mut self, name: &str, params: &Value, baseline: &Value) -> Result<Option<String>, Self::Error>;
    fn measure(&mut self, name: &str, selections: &[Vec<usize>]) -> Result<Vec<f64>, Self::Error>;
    fn measure_output(&mut self, name: &str, baseline: &Value) -> Result<f64, Self::Error>;
}
```

Evaluation is two steps with two keys (ARCH-4):

```
 body.plan(input, senses) -> output      keyed by run_key     (R-STO-02, unchanged)
 simulate(output, input, seed) -> result keyed by result_key = hash(output_hash, case_hash, SimId, settings) (D-21)
 measures(results) -> numbers            pure
```

The adapters (MVP 1 ships `ProcessSimulator` and `IdentitySimulator`):

| Option | Adapter | `guarantee` | `SimId` | Trust and replay |
|---|---|---|---|---|
| In the WASM sandbox, next to the body (Later) | `WasmSimulator`: the simulator is a component run by `sporo-sandbox` with the same settings and import rules as a body | Enforced | the component's hash | deterministic by construction; replay can re-run and verify |
| The owner's own process (MVP 1, D-29) | `ProcessSimulator`: the worker starts the owner's program and speaks the versioned protocol of R-CORE-18 over its pipes: the tuned numbers once, then batches of (input, seed) cases | Checked | a hash of the files the setup file lists, plus a version string (R-CORE-19) | the engine cannot make it deterministic, only check it (R-CORE-16, D-20). Results are stored; replay trusts them and can verify on request (§7.4) |
| Linked into the body | `IdentitySimulator`: the body's output is the result | Enforced | a constant | for habitats with no simulator: code evolution (audience 2), a fixed-body solver |

Language choice follows from the adapter, not from the engine: any language that builds a component for the first
row, any language at all for the second. The protocol of the second row and the WIT world of the first carry the same
three fields in and one out, so a simulator can move from one to the other without changing its logic.

**What may vary:** where the simulator runs; its language; how a case is passed; whether measures are owner code or
built-in ones named in the setup file; whether inputs are files or come from a generator.

**What must not:**

- One call, one case, three inputs, one result (R-CORE-14). No state between calls (R-CORE-16).
- The only luck is the input's own seed. The season seed never reaches a simulator (R-CORE-15).
- The engine runs the determinism check before the first season, whatever the adapter, and refuses the habitat by
  naming the case (R-CORE-16, D-20). For a `Checked` simulator the check also runs on a sample every season.
- The baseline goes through the same simulator and measures (R-CORE-17, P-3).
- A simulator never sees which split an input belongs to. The judge starts its own instance (§5.3).
- A fossil records `SimId` and the `guarantee`, so `sporo why` and `sporo replay` can say honestly what was promised
  and what was only checked (P-4).

**A second habitat costs no engine change.** MVP 1's exit needs a game economy written against the contract only
(D-18, R-CORE-13..17). In this design that is: a simulator behind one adapter, measures, a setup file, the ready
template. The check is FF-12.

**Conformance suite (`habitat_suite`, also `sporo habitat check`):** the same case twice gives the same bytes; the
same case in two processes gives the same bytes; two seeds give different results for some case; a second call is
not changed by a first (no state); the baseline runs; every measure named in the setup file exists and returns a
finite number on the baseline; results are valid canonical data. The MVP 0 simulator's behaviour under AC-M0-01 and
AC-M0-02 is the model for the first two.

### 6.4 S-4: stores behind traits

**Interface.** Three ports, shaped by `engine/21`:

```rust
trait BlobStore   { fn put(&self, bytes: &[u8]) -> Hash;            // idempotent; name = SHA-256
                    fn get(&self, h: &Hash) -> Option<Bytes>;       // re-hashed on read
                    fn get_promotion(&self, h: &Hash, cap: &PromotionCap) -> Option<Bytes>; }
trait MetaStore   { fn insert_if_missing<R: Row>(&self, row: R) -> Inserted;      // R-SCL-02
                    fn get<R: Row>(&self, key: &R::Key) -> Option<R>;
                    fn set_status<R: HasStatus>(&self, key: &R::Key, from: R::Status, to: R::Status) -> Cas;
                    fn scan<R: Row>(&self, range: R::Range) -> Vec<R>; }           // always in key order
trait DecisionLog { fn append(&self, d: Decision) -> Inserted;
                    fn for_season(&self, season: SeasonNo) -> Vec<Decision>; }     // in logical order
```

There is no update and no delete in `MetaStore`. Status moves by compare-and-set only. Cleanup is a separate
`Sweeper` port used by one command (R-STO-04).

| | SQLite + folder (MVP 1) | Postgres + S3-compatible (Later) |
|---|---|---|
| Writers | one: the scheduler | the scheduler role only (R-STO-01) |
| Blob-then-row | two calls in order | the same two calls; the object store's write is the first |
| `scan` order | `ORDER BY` the key | the same; never the store's natural order |
| Promotion vault | a folder only the judge can read, plus encryption | a bucket prefix and a key only the judge role has |
| Encryption at rest | file-level, key from the owner's keychain or a file (R-SEC-08) | the service's, plus the same envelope for the vault |

**What may vary:** the database, the object store, the migration tool, caching, batching.

**What must not:** names are hashes; rows are append-only except status; blob before row; results never depend on
scan order beyond the stated key; a blob read is re-hashed; end dates are honoured (R-STO-05); the split of an input
never changes (R-STO-06).

**Conformance suite (`store_suite`):** put/get round trip and idempotence; a tampered blob is refused on read;
insert-if-missing keeps the first write under concurrent writers; compare-and-set refuses a stale `from`; `scan`
returns key order after random insert order; a promotion blob cannot be read without the capability; a crash between
blob and row leaves an orphan blob and no dangling row; mark and sweep keeps everything reachable from the roots;
export from one implementation and import into another gives equal hashes for every row and blob.

The last check is also the migration path: SQLite → Postgres is `sporo store export | import`, verified by hashes.

### 6.5 S-5: the job queue

**Interface.** `JobQueue` of `engine/22` §2: `enqueue` (idempotent by `job_key`), `claim` (raises the attempt, sets a
lease), `finish` (fenced by attempt, R-SCL-01), `fail`, plus `reserve` for AI money taken with the claim (R-SCL-03).

**What may vary:** memory or Postgres; the lease length; batching; fairness between niches (a policy field, later set
by `energy`).

**What must not:** a job's identity is its key, so enqueueing twice is one job; a stale finish is refused; the order
of claims and finishes never reaches a result (the scheduler reads results back in logical order); an infra error is
retried at most 3 times and then recorded (R-DET-06).

**Conformance suite (`queue_suite`):** double enqueue is one job; two claimers never hold one attempt; a finish after
a re-claim is refused; an expired lease is claimable again; three infra errors end in `failed`; budget reserved with
a claim is released on failure; a season run with jobs finishing in shuffled order gives byte-identical rows (FF-10).

### 6.6 S-6: the proposer

**Interface.**

```rust
trait Proposer { fn request(&self, req: ProposeReq, budget: &Budget) -> Result<Ticket, Refused>;   // never blocks
                 fn poll(&self, t: &Ticket) -> Poll<AnswerRef, ProposeError>; }
trait Provider { fn id(&self) -> ModelId;                        // goes into the cache key
                 fn estimate(&self, prompt: &Prompt) -> Tokens;  // for reservation (R-AI-01)
                 fn call(&self, prompt: &Prompt, params: &Params) -> Result<RawAnswer, ProviderError>; }
```

`Proposer` is what the engine sees. `Provider` is inside the proposer process, one implementation per AI service. The
cache, the budget and "store first" belong to `Proposer` and are written once.

**What may vary:** the provider and model; prompt layout within R-AI-05; plain calls or a batch API (R-AI-07); which
niches are paused (R-AI-06).

**What must not:** the answer is stored before it is used and the first write wins (INV-6, R-DET-05); the cache key
is prompt, model, settings and sample number (R-AI-02); money is reserved before a call and a call that could pass a
cap is refused and recorded; the key and the socket exist only in the proposer process (R-SEC-07, L-7); prompts are
built from schema-shaped or made-up examples, never from raw inputs, and never from anything behind the promotion
wall; the engine never waits (R-AI-03).

**Conformance suite (`provider_suite`, run against a recorded fake):** the same request twice is one paid call; a
refused request leaves a decision and spends nothing; a late answer is stored and joins a later season; a replay with
the network removed completes; an answer containing anything is still only ever handed to the build sandbox as text.

### 6.7 S-7: the language front-end and the plan IR

**Interface.** A front-end is a pure function: source text → `Plan` or a list of coded diagnostics. The plan IR is
the only thing the engine reads (ARCH-2, R-LANG-07).

```
 cardgame.toml --TOML front-end---+
                                  +--> raw plan --checker--> PLAN (canonical, hashed) --> engine
 cardgame.sporo --language f.e.---+       ^ manifest, organ key schemas, learner level, baseline present
```

| Layer | Knows | Does not know |
|---|---|---|
| Front-end (one per syntax) | tokens, lines, keys, plain twins (R-LRN-04) | organs' meaning, templates |
| Checker (one) | the manifest, each organ's key schema, the level (R-LANG-02), the baseline rule (R-LANG-01) | syntax |
| Plan IR | typed, canonical, versioned (§8.2); every node keeps a source span for errors | which syntax made it |

**What may vary:** the syntax; the keywords; nature word or plain word first (Q-11); the full grammar (Q-4); the
level system; how errors are worded (within R-LANG-06, R-LRN-05).

**What must not:** unknown keys are errors (R-LANG-04); the same meaning written in TOML and in the language gives
the same plan hash, so moving a project from one to the other invalidates nothing (R-LANG-07); source spans are kept
out of the hashed bytes; an MVP 0 setup file keeps working (`delivery/62`).

**Conformance suite (`frontend_suite`):** a shared folder of (source, expected canonical plan) pairs, with each
example present in every syntax that can express it; every error code has a source that triggers it and an `explain`
text; plan → pretty-printed source → plan is a fixed point; the MVP 0 example file is in the folder for good.

### 6.8 S-8: runtime bindings (Later)

**Interface.** The runtime is one Rust crate with a small, C-shaped surface: `open(dir, owner_public_key)`,
`call(input_bytes) -> answer_bytes`, `report_outcome`, `feed_rumor`, `close` (`engine/22` §3). Typed wrappers are
generated per habitat from the same WIT file the body uses. A binding in another language wraps this surface; it does
not re-implement any of it.

**What may vary:** the host language (Rust, then Python); typed sugar; how the app ships the fossil folder.

**What must not:** signature and sequence checks happen inside the Rust core of the runtime, not in a binding
(R-SEC-05); the fallback chain (R-IFC-05); the call log's bytes (R-IFC-06); the input format is the same as in the
engine (R-SEC-06); the embedded sandbox uses the pinned settings.

**Conformance suite (`runtime_suite`, one data-driven suite run through each binding):** the same fossil and inputs
give the same canonical outputs as the engine's worker; an unsigned, expired or lower-sequence approval is refused; a
forced trap falls back to the previous fossil and then to the baseline, and logs both; the call log replays in the
engine to the same outputs.

### 6.9 S-9: the judge's policies

Four questions (Q-10, Q-15, Q-16, Q-17) and Q-2 were about *which* formula, scheme or test. None was about structure,
and MVP 0's answers are D-31 to D-35. Each becomes a value in the plan, read by the pure judge library or the archive,
and versioned by `judge_version` or `derivation`.

| Open point | Seam | What the plan holds | Both answers fit because |
|---|---|---|---|
| Q-16: how `less` and `more` combine; a zero baseline; what a `must` sentence is | `ScoreFormula`; `Gate` | per line: measure, direction, weight, and a *normalizer* variant; per `must`: a named check or an expression (R-ORG-16 style) | the combine rule and the zero rule are variants of one enum inside a versioned formula; a `must` is a `Gate` either way |
| Q-2: what `decks_played` is | `MeasureSet` | a measure name | a measure is an opaque named function; adding, changing or dropping one touches the habitat and the score plan only |
| Q-15: what a niche holds | `NicheScheme` + `Archive` | two functions: an *input selector* (which inputs score a candidate in this niche) and a *descriptor* (which cell a candidate falls in); plus a proposal rule (one fossil per niche, or one overall) | "score on that style's matches" is selector-by-tag with a constant descriptor; "cells of a behaviour measure" is a full selector with a measured descriptor. One archive trait serves both |
| Q-17: first population, fresh children, top 20%, mutation, season count, encodings | the `breed` organ's parameters; `derive` (§7.1) | named parameters with exact meanings; a derivation version | each is a parameter or a version, not a code path in the scheduler |
| Q-10: sign test or bootstrap, unit, confidence, gain, several niches, repeated runs | `PairedTest` + promotion policy + ledger | the test variant, the paired unit, confidence, minimum gain, a correction rule, an attempt rule | the test is a pure function from paired differences and an optional stream to a verdict; the ledger records every attempt whichever rule uses it (§5.3) |

```rust
trait Archive   { fn insert(&mut self, niche: &NicheId, card: &Scorecard, cand: CandId, rng: &mut Stream) -> Kept;
                  fn elites(&self, niche: &NicheId) -> Vec<Elite>;        // in rank order
                  fn snapshot(&self) -> CanonBytes; }                     // the archive is saved state, like an organ's
trait PairedTest { fn decide(&self, diffs: &[PairedDiff], policy: &PromotionPolicy, rng: Option<&mut Stream>) -> Verdict; }
```

**What must not vary:** gates before scores (INV-3, L-10); every `thrive` line normalized by the baseline's train
value (R-SEA-06); ties to the smaller candidate, then the smaller hash; the promotion test reads only what the judge
runner gives it and returns only a verdict (INV-2); one niche's stream never moves another's (AC-DET-02).

**The niche archive is always there.** With no `[niches]` table the scheme is one niche holding everything. So D-19
(the archive in MVP 1, the runtime hook in MVP 3) is two separate parts in this design: `Archive` in the engine, and
a `RuntimeHook` of the `niches` organ.

**Conformance suites:** `archive_suite` (insert order within a season does not matter; the snapshot round-trips;
elites come back ranked with the tie rule; a second niche changes nothing in the first) and `paired_test_suite` (a
known-better candidate passes; the baseline against itself fails; a gain under the minimum fails; and, over many
seeds, a no-better candidate passes no more often than the confidence allows — the shapes of AC-M0-11 and
`reference/92` §2.1).

### 6.10 What a seam owes the rest of the system

Every implementation, of any seam, also passes the three system-wide checks of §13: a season run with it is
byte-identical twice in separate processes (FF-3), it replays (FF-9), and it adds no forbidden dependency (FF-1).
A conformance suite lives in `sporo-conformance` as a function that takes a factory for the implementation, so a new
adapter's test file is a few lines.
