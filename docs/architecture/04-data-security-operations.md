# Architecture 04 — Data, Security and Operations

**Covers:** §8 what is stored where in each MVP, how every persisted or public format is versioned and migrated, and
what is promised to stay readable; §9 the walls as processes, keys and crossings; §10 deployment at scaling stages 1
to 3 and the observability the owner and the maintainer need.
**Index:** [`ARCHITECTURE.md`](ARCHITECTURE.md). Non-normative: rules live in `docs/spec/`.

---

## 8. Data and formats

### 8.1 Store layout per MVP

| | MVP 0 | MVP 1 | MVP 2 | MVP 3 | Later |
|---|---|---|---|---|---|
| Setup file | TOML in the repo | TOML; Level 1 text | same | Level 2 | full language |
| Metadata | none (files) | SQLite: plans, genomes, candidates, runs, scores, elites, seasons, decisions, jobs, inputs, fossils, events | + builds, ai_calls, budget, pains | same | Postgres; + calls, deployments, devices |
| Blobs | files in `data/` and `runs/` | a folder named by hash: inputs, outputs, traces, senses, organ state (niche archives), templates | + sources, build logs, AI answers | same | S3-compatible |
| Promotion data | `data/promotion/`, walled by the loader | the vault folder, walled by `PromotionCap` | the vault, walled by a process and a key | same | a walled prefix |
| Fossils | TOML in `mvp0/fossils/` | a small file in git + blobs | same | same | + engine signature, approval files |
| Queue | none | memory | memory | memory | Postgres |

A stage-1 project on disk (MVP 1 to 3). Everything the engine writes is under one folder the owner can delete to
start again; everything the owner commits is outside it.

```
 my-game/
   game.toml                 the setup file                    (owner, in git)
   baseline.toml             the current numbers               (owner, in git)
   sim/                      the simulator and measures        (owner, in git)
   inputs/train/ ...         saved cases or a generator        (owner, in git or generated)
   fossils/                  one small file per fossil         (written by sporo, committed by a person)
   .sporo/                   engine state                      (ignored by git)
     meta.sqlite             metadata + decisions log
     blobs/ab/cd...          blob store, named by SHA-256
     vault/                  promotion rows, matrices, records (written by import and judge, read by judge only)
     cache/                  compiled code per machine type    (R-SCL-06; safe to delete; never shared, R-SEC-03)
     layout                  the store layout version
```

The tables are those of `engine/21` §1. This design adds none in MVP 1 except where a proposal says so: a place for
case results (D-21) and the promotion ledger (D-23). In format 1 the season row's `organ_state_hash` is
SHA-256 of the canonical `niches` blob. The store follows that reference directly to the archive snapshot.
Only `niches` has state in MVP 1. Introducing a map when a second organ has state requires a format change
(D-73).

### 8.2 Versioning and migration of every format

Every persisted or public format carries its own format version (R-IFC-09). "Reader" means the engine, the CLI and
the runtime.

| Format | Public? | Version lives in | Who may change it | Migration | Old data |
|---|---|---|---|---|---|
| Setup file (TOML keys, then the language) | yes | the engine version that reads it; a `sporo` line when the language exists | RFC (R-REL-09) | `sporo plan migrate` rewrites the file; new keys are additive within a major | MVP 0's file keeps working (`delivery/62`) |
| Plan IR | no, but hashed | `ir_version` inside the canonical bytes | a spec change | plans are never migrated in place: an old plan row stays; the same source compiles to a new plan with a new hash | old seasons keep their old plan |
| Body world (WIT) | yes | the package version in the WIT file (R-IFC-01) | RFC | a template declares the world version it was built for; the runner keeps adapters for released versions | old bodies keep running |
| Template manifest | yes (template authors) | `manifest_version` | RFC | read-old, write-new | old templates load |
| Fossil file | yes | `format` in `[engine_fossil]`, or in `[fossil]` for MVP 0 (D-80); the pins for everything else (§7.5) | RFC | never rewritten; readers accept every released version | **old fossils keep replaying** |
| Bundle | yes | `format` in the header line (D-81) | RFC | never rewritten; readers accept every released version | old bundles keep checking |
| Approval file | yes | `format` in the signed bytes | RFC | never rewritten | an old approval stays valid until its date |
| Canonical JSON, `hash_tuple` | no, but under every hash | `derivation` and encoding versions in the pins | a spec change | a new version lives next to the old | old hashes stay valid |
| Organ state blob (niche archives in MVP 1) | no | `format` in the blob | the organ's module | refuse unknown versions and keep the old blob | old seasons replay with the old blob |
| Decisions log rows | no | `kind` is an open enum; a row carries a row version | the engine | additive only: a new kind is a new value; an old kind's meaning never changes | old logs replay |
| Metadata schema | no | `layout` + numbered migrations | the engine | forward-only, additive (a new table or column); a row is never rewritten, because rows are facts (R-STO-01) | read by newer engines |
| Blob layout | no | `layout` | the engine | `sporo store export / import`, checked by hash (§6.4) | — |
| Simulator protocol | yes | a version in the first message or the WIT package | RFC | adapters per released version | old simulators keep working |
| Runtime call log | no | a version per record | the runtime | read-old | replays until its end date (R-STO-05) |
| Worker, judge, proposer, signer messages | no | none: all processes ship in one release and refuse a peer of another version | the engine | none needed | — |
| CLI | yes | SemVer of the release (R-REL-10) | RFC | — | scripts keep working within a major |

Rules of thumb that follow:

- **Readers are generous, writers are strict.** A reader accepts every released version of a format and refuses an
  unknown one by naming it. A writer writes only the current version.
- **Facts are not migrated.** A fossil, a decision, a run row or a blob is never rewritten to a new shape. New code
  learns to read the old shape.
- **Semantics are pinned, not assumed.** Where a version changes meaning and not only shape (score math, seed
  derivation, sandbox settings), the old meaning stays in the code next to the new one (§7.5).
- **`0.x` may break setup files and the CLI** (R-REL-10). It does not break fossil replay: that promise starts with
  the first fossil a person outside the repo makes, which is MVP 1.

### 8.3 Compatibility promises, in one place

| Promise | Since | Guarded by |
|---|---|---|
| A fossil replays byte for byte from its stored files, on the same CPU type and sandbox settings | MVP 0 (in its own form), MVP 1 | FF-3, FF-8; P-4 |
| An old fossil still replays on a newer engine | MVP 1 | the fossil corpus (FF-8), R-DET-13 |
| A stored season replays to the same winners with the engine that ran it | MVP 1 | FF-9, R-QA-06 |
| The MVP 0 setup file still runs | MVP 1 | the front-end suite (§6.7) |
| A hash, once written, always names the same bytes | MVP 1 | FF-7 |
| Data past its end date is gone and nothing live depends on it | MVP 1 | the store suite (§6.4) |

---

## 9. Security architecture

### 9.1 Walls mapped to processes

Each wall of `engine/25` §2 is a process boundary and a link-time boundary. The table is the whole design: which
process, what it can reach, what it holds.

| Process | Runs | Network | Database | Blob store | Secrets | From |
|---|---|---|---|---|---|---|
| CLI / scheduler | trusted engine code, organs | none | read, write (the only writer) | read, write; no vault | store encryption key | MVP 1 |
| Worker | trusted host + **untrusted** body, and the simulator | none | none, results go to the driver (R-SEC-02) | loaded inputs only in MVP 1, read-only job handles in stage 2 | none; empty environment | MVP 1 thread, stage 2 process |
| Judge private runner | trusted host + the simulator, on promotion data | none | read; writes only claims and verdicts | read; **the only vault reader** | `PromotionCap`, from MVP 2 the vault key | MVP 1 process |
| Build worker host | trusted | none | none | writes build outputs through the scheduler | none | MVP 2 |
| Build sandbox (microVM) | **untrusted** source, pinned toolchain | none | none | a read-only root, one output file | none; empty environment (R-SEC-01, R-SEC-07) | MVP 2 |
| Proposer | trusted | the AI provider only | its own tables through the scheduler, or a narrow role | writes answers | **the AI key** | MVP 2 |
| Signer | trusted, tiny | none | none | none | **the engine's signing key** | Later |
| Runtime (in the owner's app) | trusted runtime + an **approved** fossil | the app's own; one channel to the engine | none | the fossil folder, read-only | the owner's **public** key only | Later |
| Owner's device | the owner's CLI | — | — | — | **the owner's signing key**; a recovery key offline | Later |

At stage 1 the first two rows are one process and the judge runner is another (D-59). The boundaries still exist as
crates and types (L-5 to L-9), so the move to stage 2 adds walls without changing logic. This is the honest reading of
MVP 1's safety: the run sandbox is a wall from day one. The promotion wall is a compile-time wall and a process that
shares the user's file access. The worker wall is a compile-time wall until it becomes a process.

### 9.2 The promotion wall, three layers deep

INV-2 is the wall most likely to leak quietly, so it gets three independent layers:

1. **Types.** Reading a promotion blob needs a `PromotionCap` value. Only `sporo-judge-runner` can construct one
   (L-9). The search's code cannot open the vault without one. This is the engine's form of AC-M0-05. Import holds a
   write-only handle, and the shared blob folder refuses the vault's path.
2. **Process and key.** The runner is its own process (D-59, D-79). From MVP 2 the vault is encrypted with a key only it
   holds. Promotion rows and outputs are written inside the vault and never to the shared blob store (R-SEC-04).
3. **Protocol.** The only message out is the verdict with its totals and hashes (§5.3). The message type has no field
   for bytes or free text. Errors leave as a category (R-ARC-07). Their details stay in the vault.

Around them: input rows carry their split from the moment they are saved (R-STO-06); the proposer builds prompts from
train-side data only; a test runs a whole search with the vault removed (FF-5); and a canary value planted in the
promotion set must never appear in any train-side row, blob, log or prompt (FF-6).

### 9.3 What crosses each boundary

| Boundary (§2.3) | Enforced by | Checked on the trusted side |
|---|---|---|
| B1 owner ↔ engine | the front-end and checker; signature checks | setup file against the manifest; approvals against the owner's public key |
| B2 engine ↔ candidate | Wasmtime, the fixed import set, fuel, memory min = max, a separate process | output against the output type; the trace is host-made (R-ARC-04); results re-checked by the scheduler |
| B3 engine ↔ build | the microVM, no network, a read-only root, vendored libraries only | the output is a component that passes the import check; logs are cut and quoted before any reuse |
| B4 search ↔ promotion | §9.2 | — |
| B5 engine ↔ AI | the proposer process; prompts built from schema-shaped examples | the answer is only ever text for B3; it has no tools and names no file |
| B6 engine ↔ app | the signed approval; redaction at the runtime, before anything leaves the app | sequence number, valid-until date, bundle hash |

### 9.4 Keys

| Key | Held by | Used for | If lost or stolen |
|---|---|---|---|
| Owner's signing key | the owner's device | approvals (R-IFC-08) | the offline recovery key signs a key change; details are D-42 |
| Recovery key | offline | replacing the owner's key | — |
| Engine signing key | the signer process | the fossil's engine signature | a new key; old fossils stay verifiable by the old public key |
| Owner's public key | built into the runtime | verifying approvals | — |
| AI key | the proposer process | provider calls | revoke at the provider; the cap bounds the loss (R-AI-01) |
| Store encryption key | scheduler | inputs and call logs at rest (R-SEC-08) | re-encrypt |
| Vault key | the judge runner | promotion data | make a new promotion set |
| Device keys | enrolled devices' secure hardware | signing rumors (R-ORG-20) | revoke the device row |

No key is ever an environment variable of a sandboxed process, and no key is ever in a blob.

### 9.5 Defence in depth

The sandbox is never the only wall (`engine/25` §1). If a candidate escaped Wasmtime inside a stage-2 worker it would
find: no network, no database handle, no secrets, read-only blobs for one job, and a scheduler that re-checks what it
sends back. If every engine wall failed, new code still reaches the owner's app only through a signature made on the
owner's device (INV-4).

---

## 10. Deployment, scaling and observability

### 10.1 Topologies

The same job model at every size (`engine/26` §1). Each stage changes wiring in ring 4 and adds adapters in ring 3.

```
 Stage 1: one process (MVP 1 and 2, learning, the examples)

   $ sporo run game.toml
   +-----------------------------------------------------------+
   | sporo                                                     |
   |  scheduler -- queue (memory) -- thread pool of workers    |      my-game/.sporo/
   |      |              each worker: its own Wasmtime store   |----> meta.sqlite, blobs/, vault/
   |  judge library + judge runner as a code path              |
   +-----------------------------------------------------------+
   + proposer process and build microVM from MVP 2 (the only extra processes)


 Stage 2: one machine, many processes (one owner, nightly seasons, stronger walls)

   +-----------+   pipes    +---------------+  +---------------+
   | scheduler |<---------->| sporo-worker  |  | sporo-worker  | ...   no network, no DB
   | (the only |            +---------------+  +---------------+
   |  writer)  |<---------->| sporo-judge-runner |   vault key
   |           |<---------->| sporo-proposerd    |   AI key, one socket
   +-----+-----+<---------->| build worker + microVM |
         |                  | sporo-signerd (Later)  |   engine key
         v
   meta.sqlite, blobs/      (same stores as stage 1)


 Stage 3: many machines (Later: big populations or many projects)

   +-----------+ +-----------+        +-----------------------------+
   | scheduler | | scheduler |  ...   | Postgres: metadata, queue   |   SELECT ... FOR UPDATE SKIP LOCKED
   +-----+-----+ +-----+-----+        +-----------------------------+
         |  no leader: season steps by compare-and-set (R-SEA-01)
   +-----v-----+ +-----------+ +-----------+   +---------------------------+
   | test      | | test      | | build     |   | S3-compatible blob store  |
   | workers   | | workers   | | workers   |   +---------------------------+
   +-----------+ +-----------+ +-----------+
   stateless; they claim jobs, read blobs, return results to a scheduler role that writes (R-STO-01)
```

| Moves between stages | Stage 1 → 2 | Stage 2 → 3 |
|---|---|---|
| Code that changes | ring 4 wiring: threads become child processes; the pipe transport for the existing messages | ring 3: `queue-pg`, `store-pg`, `store-s3`; a network transport for the same messages |
| Code that does not | rings 1 and 2; every adapter | rings 1 and 2; the sandbox, habitat, grow, proposer |
| New risks | message framing | leases and clocks across machines (fencing, R-SCL-01); per-machine-type code caches (R-SCL-06); a CPU type that differs between workers (P-4) |

At stage 3 workers of different CPU types may disagree on a run. The design answer: a job records the machine type
that ran it; a season is pinned to one machine type; other types are used only after a replay check passes on them.

### 10.2 Sizing

The rough estimate of `engine/26` §3 is a hypothesis until measured (D-40). The architecture's part is to make the
measurement cheap: each job records fuel, wall time, the stage it stopped at and the cache hits, as events (§10.3).
The first numbers to measure in MVP 1: sandbox start cost with copy-on-write setup off, cost per case of a real
simulator under each adapter of §6.3, and the share of runs answered from the cache.

### 10.3 Observability

Two kinds of data, kept apart on purpose:

| | Facts | Telemetry |
|---|---|---|
| What | rows and blobs: lineage, traces, scorecards, decisions | timings, queue depth, worker ids, cache hits |
| Deterministic | yes: part of what replays | no |
| May feed a result | yes | **never** (INV-1). It lives in `events` and metrics only |
| Used by | `why`, `diff`, `debug`, `replay`, `step` | `cost`, the dashboard, the maintainer |

**Owner commands and where their data comes from.**

| Command | Answers | Reads |
|---|---|---|
| `sporo why CAND [PATH]` | which genes, rules, forces, trails or rumors decided an output (R-ARC-08); in MVP 1 the rules and the ancestor of each changed value (D-84) | the host-recorded trace of the run (R-ARC-04); the family tree; the senses snapshot's parts by organ |
| `sporo diff [LEFT] RIGHT` | what changed in behaviour between two fossils (R-SEA-12); in MVP 1 between two candidates, or a candidate and the baseline (D-84) | stored outputs of both on the same inputs; both scorecards; pain results; cost events |
| `sporo debug CAND [CASE]` | one candidate on one input: backtrace, fuel profile (R-ARC-07); of its promotion test only the category and unit count (D-84) | a level-2 replay of one run (§7.4); in MVP 1 the body grown again, and with CASE one simulator run |
| `sporo replay` | whether a fossil or a season still replays | §7.4 |
| `sporo step` | one season step at a time (R-LRN-06) | the season transition function, called once (§3.4) |
| `sporo run FILE [--workers N]` | run id, each season, best candidate and score, the promotion test, a passed fossil's file | checked setup, fast mode, seeded recheck (D-75) |
| `sporo run abandon RUN_ID` | release an unfinished run permanently | all open seasons and Current elites (D-75) |
| `sporo fossil check FILE`, `sporo fossil export FOSSIL BUNDLE` | whether a fossil or bundle still proves its hashes and output; a bundle that needs no store | the file, and the store for a plain fossil (D-82) |
| `sporo plan check`, `sporo plan show`, `explain` | the checked plan; an error code's meaning | the plan IR; the error catalogue |
| `sporo cost` | money and CPU per niche, season and fossil (R-AI-08) | `budget`, `ai_calls`, fuel on run rows, job events |
| `sporo habitat check` | whether a simulator keeps the contract | the habitat suite (§6.3) |
| the inbox | every question for the owner in one place | pains, quarantines, put-aways, proposed fossils; a daily cap |

**Traces.** Two different things share the word. The *rule trace* is a fact: which rules of a body ran, recorded by
the host, stored with the run. An *operational trace* is telemetry: spans for season → step → job → stage → run,
carrying only hashes and keys, never input or output bytes (R-SEC-08). The span ids come from job keys, so a trace
can be joined to the facts it produced.

**Metrics** (stage 2 and up; at stage 1 the same numbers are a table at the end of `sporo run`):

| Group | Metrics |
|---|---|
| Season | time per step; children born, built, out at each stage, surviving, kept; best score per niche against the baseline |
| Work | jobs queued, claimed, retried, stale finishes refused; infra errors; lease expiries |
| Cache | run, result and build hits against misses; blob store size; orphans found by the sweep |
| Sandbox | fuel per run (a histogram); out-of-fuel, out-of-memory, traps; start cost |
| AI | calls, cache hits, refusals by cap, late answers, money against the caps |
| Walls | promotion tests run per set (the ledger); import checks refused; habitat checks failed |
| Live (Later) | calls, fallbacks to previous and to baseline, quarantines, shadow sample rate, approvals and rollbacks |

**The audit log.** The `events` table records who did what: actor, kind, a payload hash. It is append-only and is
the one place a wall-clock time is stored on purpose. Nothing reads it to compute a result.
