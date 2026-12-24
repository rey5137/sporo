# 20 — Architecture

**Covers:** the engine's layers and its 17 components, body templates and the two roads of `grow`, the seven plug
points organs use, and the tech choices.
**Read when:** adding an engine part, wiring an organ, or choosing a library.
**Owns:** `R-ARC-*`. From MVP 1; MVP 0 is a Python stand-in (`mvp0/30`).
**How it is built** (crates, flows, seams, checks; design, not rules): `docs/architecture/ARCHITECTURE.md`.

---

## 1. At a glance

Sporo is one Rust program, a small database and a folder of files named by their hash. Each season it makes children,
builds them into WASM, runs them in a locked sandbox, scores them, and keeps the best of each niche. Only a signed
fossil the owner said yes to ever meets real users.

```
What the owner gives:  Setup file | Pains and inbox | Yes or no
            |  plan, pains, yes
            v
Engine:  Parser + checker | Season scheduler (the center) | Organs (7 plug points)
         Breeder | AI proposer | Grow + build | Sandbox | Judge
            ^  read and write by hash
            v
Stores:  Metadata DB | Blob store | Replay store | Fossil registry
            |  signed fossil (down)        ^ calls, outcomes (up)
            v                              |
Live:    Deploy + signer | The owner's app + Sporo runtime
```

The season scheduler is the center: it hands out jobs, and every other part does one job.

| # | Component | Its job | In → out | MVP |
|---|---|---|---|---|
| 1 | Parser and checker | reads setup files, checks them against the template's manifest and the learner level | text → plan | 1 |
| 2 | Gene model | gene kinds and the seed genome | plan → genome | 1 |
| 3 | Template kit | body templates with manifests; `sporo template new` and `test` | Rust code → template | 1 |
| 4 | Grow (builder) | turns genes into one WASM body | genome → body | 1 |
| 5 | AI proposer | writes, mixes or simplifies code genes; output is untrusted text | prompt → source | 2 |
| 6 | Sandbox runner | runs a body with fuel and memory limits, no network, no clock | body, input, senses → output | 1 |
| 7 | Judge | runs gates and `thrive` scores; owns the promotion set and its private runner | outputs → scorecard | 0, 1 |
| 8 | Population store and niche archive | all candidates and the best few of each niche | scorecards → elites | 0, 1 |
| 9 | Season scheduler | moves each season through its steps as jobs | plan → season | 0, 1 |
| 10 | Breeder | picks parents, mixes genes, mutates, adds fresh seeds | elites → children | 0, 1 |
| 11 | Organs | plug-ins at seven points (§3) | season data → senses, gates, children | per organ |
| 12 | Replay store and sleep | saved inputs and pain tests; proposes simpler children at night | saved inputs → children | 1, 3 |
| 13 | Owner inbox | one place for every question: pains, strange inputs, put-aways, fossils; 5 a day by default | questions → answers | 2 |
| 14 | Fossil registry | signed bundles with lineage, in git | winner → fossil | 0, 1 |
| 15 | Deploy and signer | shadow in the engine, the owner's yes, signed approval, rollback | fossil → approval file | Later |
| 16 | Sporo runtime | a small library in the owner's app: checks signatures, runs the live fossil, logs calls | request → answer, log | Later |
| 17 | Command line tool | `why`, `diff`, `debug`, `explain`, `plan show`, `step`, `approve`, `rollback`, `cost`, `replay` | store → reports | 0, 1 |

**R-ARC-01** `MVP1` The engine reads and writes the stores only by hash (INV-8). Only a signed fossil crosses into the
owner's app (INV-4).

## 2. Body templates and the two roads of `grow`

A body template is the program skeleton for one kind of problem, such as tuning a game's numbers or scheduling
jobs. It is a WASM component plus a manifest. The manifest lists the genes it reads (name, kind, range), its rule table, the helper slots
code genes may fill (each with its WIT shape), and the body libraries it uses. The parser checks the setup file
against this manifest (R-LANG-02).

**R-ARC-02** `MVP1` **Parameter road.** Most genes are numbers, choices, lists and grow rules. The template reads them as
data; no compiler runs, so a child costs almost nothing.

**R-ARC-03** `MVP2` **Code road.** A code gene holds source text. Grow compiles it with a pinned compiler in the build
sandbox (`engine/25` R-SEC-01) into one helper slot. Builds are cached by the hash of source, compiler and flags.

**R-ARC-04** `MVP1` **The template records the trace.** The template, not the candidate, records which rules ran. Each
rule gets a stable id from the hash of its gene path (D-71), so ids survive mutation; helper code shows as one step. The
trace drives `sporo why` and `metabolism`, so a candidate must not be able to fake it.

The honest cost: for each new kind of problem someone writes the template once. Sporo ships example templates, but
cannot skip this step, so "you do not write the program" is true only after a template exists. The aim is a manifest and
under 50 lines of code (D-39). For the first audience the aim is that number tuning needs no template of their own, only
a simulator (D-17, D-29, `concept/10` §6).

## 3. Plug points

**R-ARC-05** `MVP1` Organs plug in at these seven points only (INV-7):

| Plug point | What it may change |
|---|---|
| Body library | code inside the body template |
| Senses provider | the frozen senses snapshot for the season |
| Gate | one more pass or fail check |
| Policy | scheduler numbers: CPU share, change size, what is kept |
| Variation | makes new genomes from old ones |
| Outcome feed | real results sent back by the app, such as "trip was fast" |
| Runtime hook | runs in the app next to the live fossil: checks input, routes to a niche's fossil, reads signed rumors |

The organ-to-plug-point table is `concept/11` §1.

**R-ARC-06** `MVP1` Organs are built into the engine (Rust), never loaded at run time. Organ state never lives only in
memory. A pure function takes old state and season results to new state, saved as a blob whose hash goes on
the season row. MVP 1 updates niche archives directly (D-73). The `observe` method arrives with the first
organ that needs the shared trait (`engine/22` §2).

## 4. Command line

**R-ARC-07** `MVP1` `sporo debug` grows one candidate's body again and, for one train case, runs the simulator once,
with a named backtrace and a fuel profile. Of a promotion test it shows only a category and a count (INV-2). → D-84

**R-ARC-08** `MVP1` `sporo why` names the genes, rules, forces, trails or rumors that decided an output, from the
host-recorded trace (R-ARC-04). In MVP 1 these are the rules and the ancestors each changed value came from.
`sporo diff` shows behaviour (`engine/23` R-SEA-12). → D-84

## 5. Tech choices

| Part | Choice | Why | Other option |
|---|---|---|---|
| First test (MVP 0) | Python | fast to write; good search libraries | start in Rust |
| Engine language | Rust, from MVP 1 | Wasmtime is native Rust; one binary; safe threads | Python with wasmtime-py |
| WASM runtime | Wasmtime | fuel, determinism settings, component model | wasmi (an interpreter) |
| Body interface | typed WIT, made per habitat | one typed shape for every language | bytes plus JSON (kept as a fallback) |
| Python candidates | componentize-py with WASI-Virt | builds a component straight from a WIT file | add later, after Rust |
| Build sandbox | gVisor or Firecracker microVM | a stronger wall than a container | plain container, MVP 2 tests only |
| Niche archive in MVP 0 | pyribs | MIT-licensed MAP-Elites archives in Python | write it by hand |
| Metadata | SQLite, then Postgres | no setup at first | — |
| Blob store | local folder, then S3-compatible | files named by hash | git LFS |
| Hash | SHA-256 | standard everywhere | BLAKE3 |
| Signatures | minisign (Ed25519) | small and simple | Sigstore |
| Random | ChaCha20 streams | same numbers on every machine | — |
| Setup file | TOML, and from MVP 1 also our own language | ship the engine before the language | keep TOML longer |
| Pain check rules | a tiny expression language | no code runs inside a check | CEL |
| AI code search | ideas from OpenEvolve | staged testing, islands, MAP-Elites | wrap OpenEvolve for the first code-road test |
| Routing baseline | OR-Tools, single thread, solution limit | same result on every run | a time limit (machine-dependent) |

## 6. Layering

**R-ARC-09** `MVP1` **The code that decides results does no I/O.** The engine's deciding code (types, canonical
bytes, seed derivation, the season's steps, breeding, scoring, organs) reads no file, network, clock, environment or
global generator; it reaches the world only through traits that the outer parts implement (INV-1). Organs depend only
on that core (INV-7). In the engine, only the sandbox part links the WASM runtime, only the proposer opens a network connection
(`engine/25` R-SEC-07), and only the judge's promotion runner can open the promotion set (INV-2). A test reads the
dependency graph and fails when one of these directions is broken.
