# Architecture 05 — Evolution, Decisions, Risks

**Covers:** §11 what appears, changes and stays stable in each MVP, and where every Later organ lives; §12 the
load-bearing architecture decisions, how each open question is absorbed, and new questions proposed to the
maintainer; §13 architectural risks and the automated checks (fitness functions) that keep the design honest.
**Index:** [`ARCHITECTURE.md`](ARCHITECTURE.md). Non-normative: rules live in `docs/spec/`.

---

## 11. Evolution roadmap

### 11.1 Per MVP

Scope per MVP is `delivery/62` §1 and `SPEC.md` §4. This table adds only the architectural view. Nothing in a later
column is created early (R-REL-02).

| | Appears | Changes | Stays stable | Seams it leans on |
|---|---|---|---|---|
| **MVP 0** | the `sporo0` package: setup reader, built-in simulator, body function, judge, search with pyribs, fossil file, CLI | — | the ideas: three inputs, the split, gates first, baseline, streams, fossil | none in code; it *settles* S-9's values (Q-10, Q-15, Q-16, Q-17) and the first habitat (Q-1, Q-2) |
| **MVP 1** | the workspace: `core`, `plan` (TOML, Level 1), `organs` (`seed`/`grow`, `thrive`, `population`, `breed`, the `niches` archive, D-19), `judge`, `engine`, `store-sqlite`, `store-fs`, `queue-mem`, `sandbox`, `habitat`, `grow` (parameter road), `body-sdk`, the number-tuning template (D-17), `conformance`, the CLI with `run`, `why`, `diff`, `debug`, `replay`; two game habitats (D-18) | `mvp0/` becomes the reference test and is not grown further | every MVP 0 idea, now as types; the MVP 0 setup file | S-2, S-3, S-4, S-5, S-7, S-9 are all born here with their first implementation and their suite |
| **MVP 2** | `proposer` + `sporo-proposerd`; the code road in `grow`; the build worker and microVM; the `pain` organ and stage C; the inbox; the judge runner as a process; tables: builds, ai_calls, budget, pains | wiring: the judge runner and proposer leave the main process. `Origin` gains AI variants already sketched in `engine/22` §2 | rings 1 and 2 except additive variants; the stores' traits; the body world; the fossil format (it already has `sources`) | S-6 (new), S-2 (second road), S-1 (`pain` is a gate), §7.2 (AI rows in the decisions log) |
| **MVP 3** | organs `temperature`, `sleep`; one fossil per niche (the routing hook R-ORG-12 is Later, D-27); learner mode in `plan` (levels 1 and 2, plain twins) and a learner policy; `sporo step`; pinned pure math in `core` (R-DET-10) | the season machine gains the `slept` state it already reserves; Level 2 in the front-end | the scheduler's loop, the worker, the judge, the stores | S-1 (policy, variation, gate), S-7 (levels), ARCH-3 (`step` is one transition) |
| **Later** | `signer` + `sporo-signerd`; `runtime` and its bindings; shadow; approvals; the six Later organs; Python bodies; `queue-pg`, `store-pg`, `store-s3`; the language's full grammar; `cost`; a dashboard | wiring for stage 3; the fossil gains its signature table | everything in rings 1 and 2 except additive variants; every stored fossil | S-8 (new), S-4 and S-5 (second implementations), S-1 (runtime hooks, outcome feed), §5.6, §5.7 |

What "stays stable" means in practice: from MVP 1 on, a change is expected to be one of *add a crate*, *add a module*,
*add an enum variant*, *add a defaulted trait method*, *add a table*, *add a format version*. A change that edits a
port's existing method, a state machine's existing arrow, a key's inputs or a released format is an architecture
change and goes through R-REL-08 or R-REL-09.

### 11.2 Every Later organ has a home

No core contract changes for any of them. Each row names the plug points from `concept/11` §1, where the organ's
logic and data go, and the one thing the engine already provides that it needs.

| Organ | Plug points | Engine side (`sporo-organs` module) | Data | Runtime side | Already-present hook it uses |
|---|---|---|---|---|---|
| `energy`, `bid` | policy | `policy` sets each niche's share and each candidate's CPU and memory inside `SeasonPlan`; `observe` keeps ranks | state blob: last ranks, spend | — | `SeasonPlan` budget fields; the queue's fairness field (§6.5) |
| `metabolism`, `protect` | outcome feed, variation, policy | `observe` counts real use per rule id from call logs and traces; `vary` proposes children without hungry rules; `policy` marks what is kept | state blob: hunger per rule id; the fossil bed is rows + blobs that are roots for the sweep | — | stable rule ids from gene paths (R-ARC-04); the inbox for the owner's yes (R-ORG-18) |
| `trail` | outcome feed, senses | `observe` adds marks from outcomes and fades them; `senses` emits a frozen copy (R-ORG-19) | state blob: the marks | — | outcomes in `SeasonResults`; the senses snapshot and its cut-off (R-SEA-02) |
| `field` | body library | none: no engine-side state | — | — | a library in `sporo-body-sdk`, listed in a template's manifest; its forces show in the rule trace for `why` |
| `herd` | runtime hook, senses | `observe` folds verified rumors (they arrive by the outcome feed); `senses` emits the believed ones | devices table; state blob: rumor tallies | `RuntimeHook` verifies signatures, replay protection and one vote per person (R-ORG-20) | the outcome feed; the cut-off; the one cap on all rumors is applied in `senses` |
| `immune` | runtime hook, senses, gate | `observe` learns "normal" from saved inputs; `senses` emits the model; `gates` adds the crash check | state blob: the model | `RuntimeHook` returns `quarantine`; the inbox batches the questions | the hook verdict type already has `quarantine` (§6.1); the cost of R-ORG-21 is a measure (D-26) |

Checks that this table is true, not hoped: when a Later organ is built, its change touches `sporo-organs`, the
front-end's key schema, the registry, `sporo-body-sdk` or `sporo-runtime` where the row says so, and tests. If it
needs to touch `sporo-engine`, `sporo-judge`, `sporo-sandbox` or a store adapter beyond an additive variant, the
organ trait was wrong and the change needs a decision first.

---

## 12. Architecture decisions and open questions

### 12.1 Decisions

Each is a choice this design makes on top of the spec's own decisions (D-1 to D-20). They bind nothing until the
maintainer accepts them; the three that needed a rule are in §12.4.

**ARCH-1 — A pure core, with ports in the core and adapters outside.**
*Context.* INV-1 forbids clocks, global generators and unordered listings in anything that reaches a result. A
convention will be broken once the code is large.
*Decision.* Rings 1 and 2 do no I/O and take every outside effect through a port trait. Checked by L-1 to L-4.
*Consequences.* Determinism bugs can only come from ring 3 or from math. Tests of the engine need no files. More
traits than a small program would have; MVP 1 pays this up front. Builds on D-14, D-15.

**ARCH-2 — One plan IR between every front-end and the engine.**
*Context.* P-5: TOML now, a language later, and the MVP 0 file must keep running.
*Decision.* Front-ends produce a canonical, versioned plan. The engine reads nothing else. The same meaning gives
the same plan hash (R-LANG-07).
*Consequences.* The language can be designed late (Q-4) at no cost to the engine. Moving a project between syntaxes
keeps every cache entry. Errors need source spans carried beside the plan.

**ARCH-3 — A season is a pure step function over stored state.**
*Context.* R-SEA-01 wants no leader and safe reruns; R-LRN-06 wants single steps; replay wants the same code.
*Decision.* `step(season row, stored facts) -> (next state, jobs)`. The scheduler is a loop around it with no memory.
*Consequences.* Crash recovery, `sporo step`, replay and stage 3 all use one function. Anything a step needs must be
in a store first, which costs some writes.

**ARCH-4 — Evaluation is two keyed steps: the body's run, then the habitat's case result.**
*Context.* The simulator may sit outside the sandbox (D-29), and R-STO-02's `run_key` has no place for the simulator's identity. Folding the simulator
into the run would either break that key or hide a result-deciding input.
*Decision.* Keep `run_key` as it is. Give the simulator's result its own key that includes the simulator's identity
(§3.2, §6.3).
*Consequences.* Every simulator adapter is one adapter behind S-3. A changed simulator re-runs simulations but not bodies. Habitats
with no simulator use an identity adapter. Case results go in the `results` table (D-21, R-STO-07). Builds on D-17, D-20.

**ARCH-5 — The promotion split is opened only with a capability.**
*Context.* INV-2; MVP 0 proves the wall with a loader that cannot open a folder. A process wall comes only in MVP 2.
*Decision.* A `PromotionCap` type that one binary can construct; a store method that needs it; a verdict type that
cannot carry data (§9.2).
*Consequences.* The wall is real in MVP 1's single process and becomes stronger, not different, in MVP 2. Builds on
D-4.

**ARCH-6 — Walls are processes; processes are thin binaries over shared crates.**
*Context.* R-SEC-02, R-SEC-04, R-SEC-05, R-SEC-07 each name a process that must lack something.
*Decision.* One role, one small binary that links only what the role needs (L-5 to L-8). At stage 1 the roles are
threads or code paths behind the same message types.
*Consequences.* "Has no network" is a link-time fact. Stage 1 to 2 is wiring. More binaries to ship; the CLI starts
them, so the owner still runs one command. Builds on D-2, D-8.

**ARCH-7 — Organs are a static registry with versioned, saved state.**
*Context.* R-ARC-06, INV-7, and twelve organs arriving over four MVPs.
*Decision.* One trait, defaulted methods per plug point, a fixed order, state as a versioned blob with `migrate`.
*Consequences.* A new organ is a module. Organs cannot be added by an owner; that is a non-goal. Builds on D-15.

**ARCH-8 — Every stored format has a version; semantics are pinned next to the data.**
*Context.* "Old fossils keep replaying" must survive years of engine changes.
*Decision.* A format version in every persisted or public format (R-IFC-09); a pin for every meaning that can change
(judge version, derivation, sandbox settings, runtime); old meanings stay compiled in (§7.5, §8.2).
*Consequences.* The engine carries old code paths. A corpus of old fossils is part of CI (FF-8).

**ARCH-9 — Replay is the same driver with recorded ports.**
*Context.* A separate replay engine would drift from the real one.
*Decision.* Swap ports (§7.4); never fork logic.
*Consequences.* Replay tests the real code. Every impure fact must pass through a port, which is ARCH-1 again.

**ARCH-10 — MVP 0 and the engine share ideas and test vectors, not code.**
*Context.* D-14; P-2; MVP 0 must stay lean.
*Decision.* No shared library. §4.4 maps modules to crates. The two do not agree on bytes: MVP 1 starts fresh with ChaCha20
streams and its own encodings (D-25).
*Consequences.* MVP 0 carries no engine weight. Its lessons arrive as decisions (D-n) and vectors.

### 12.2 The questions and the seam that absorbs each

This design settles none of them; `reference/92` does (D-30 to D-47). The table shows that each answer fits without a
structural change.

| Question | Still open | Absorbed by | What changes when it is settled |
|---|---|---|---|
| Q-1 the card game, `plan`'s input and output, the baseline | settled, D-30 | S-3: the simulator is behind one call; the body's types come from the habitat | MVP 0's `sim.py`, `body.py` and data. Nothing in the engine |
| Q-2 `decks_played` | settled, D-31 | S-3 `MeasureSet`, S-9 | one measure, or one line less in the example file |
| Q-10 the promotion test | settled, D-35 | S-9 `PairedTest`, the promotion policy, the ledger (§5.3) | values in the score plan; one test variant |
| Q-15 what a niche holds | settled, D-33 | S-9 `NicheScheme` (input selector + descriptor) and `Archive` | which scheme the `[niches]` table compiles to; the proposal rule |
| Q-16 the scoring formula | settled, D-32 | S-9 `ScoreFormula`, versioned by `judge_version`; `Gate` for `must` | one formula version; whether a `must` is a named check or an expression |
| Q-17 the search's details and encodings | settled, D-34 | `breed`'s parameters; `derive` and `hash_tuple` behind one module with a version (§7.1) | parameter meanings; derivation version 1 |
| Q-18 where the simulator runs, its languages, the call | no: D-17, D-29 | S-3: `ProcessSimulator` in MVP 1; `WasmSimulator` later | settled |
| Q-19 the second habitat | settled, D-18 | S-3 | a second simulator and setup file; FF-12 proves no engine change |
| Q-20 `niches` in MVP 1 | settled, D-19 | S-9 `Archive` in MVP 1; the `niches` `RuntimeHook` later | — |
| Q-3 math of `grow`, `field`, `trail` | settled, D-37 | S-2 (grow rules in the manifest), S-1 | organ and template internals |
| Q-4 the grammar | settled, D-38 | S-7 | a second front-end |
| Q-5 how small a template can be | settled, D-39, D-17 | S-2, `sporo-body-sdk` | the kit |
| Q-6 prompt injection | settled, D-41 | S-6 prompt building; B3 and B5 | prompt layout |
| Q-7 key recovery, enrolment | settled, D-42 | §9.4; the devices table | CLI flows |
| Q-8 deletion rules | settled, D-43 | S-4 end dates and the sweep | policy values |
| Q-9 reproducible Python builds | settled, D-44 | S-2: replay uses stored components | only the audit job |
| Q-11 nature or plain word first | settled, D-45 | S-7 | front-end display |
| Q-12 real sizes | settled, D-40 | S-5, §10.2 | defaults |
| Q-13, Q-14 | settled, D-46, D-47 | not architectural | — |

### 12.3 New questions, proposed

These came up while designing. They are proposals for `reference/92`, not decisions.

| | Question | Why it matters | Options |
|---|---|---|---|
| **PQ-A** (settled: D-21) | Where are case results stored, and is the simulator's identity part of a key? | R-STO-02 lists what decides a run; the simulator is not on the list, yet it decides every score (ARCH-4) | a `results` table keyed by `result_key`; or widen `run_key` with a simulator id; or treat the simulator as part of the input set's hash |
| **PQ-B** (settled: D-22) | On the parameter road, how do genes reach the template, and what is `body_hash`? | the fossil names "the WASM file", but with no compile step the file is the template and the genes are data | genes passed at instantiation, `body_hash` over (template, genes); or genes spliced into a data section so each body is its own file |
| **PQ-C** (settled: D-23) | Is the promotion ledger a stored table, and is the vault a named part of the blob store? | Q-10's "repeated runs" needs a count; R-SEC-04 needs a place only the judge reads | a `promotion_tests` table + a vault prefix; or the ledger as events only |
| **PQ-D** (settled: D-24) | How far does *season* replay reach across engine versions? | `engine/24` promises replay from stored files; it does not say with which engine | same version only (this design, §7.5); or every `0.x` minor; or as far as the corpus is green |
| **PQ-E** (settled: D-25) | Should the engine reproduce MVP 0's bytes (seed derivation, a fossil's scores) or only its ideas? | decides whether Q-17's encoding is chosen for Python alone or for both | vectors shared (ARCH-10); or MVP 1 starts fresh with ChaCha20 and its own layout |
| **PQ-F** (settled: D-26) | Is `immune`'s quarantine cost a measure? | R-ORG-21 puts a cost in the score, but `immune` has no policy plug point | a built-in measure over outputs that carry a quarantine mark; or add policy to `immune`'s plug points |
| **PQ-H** (settled: D-27) | Where does the `niches` routing hook run in MVP 3? | R-ORG-12 is tagged MVP 3 (D-19), but the runtime library it would run in is Later (R-RDM-04) | the same `RuntimeHook` code, called by the engine when it runs fossils (shadow-style), until the runtime exists; or move the hook to the runtime's MVP |
| **PQ-G** (settled: D-28) | The engine folder's name and whether role binaries ship as one multi-call binary | R-REL-01 leaves the name open; ARCH-6 wants thin binaries, audience 1 wants one download | separate binaries in one archive; or one binary that re-executes itself per role with the link-time checks done on features |

### 12.4 Rules added to the spec for this design

The architecture is non-normative. Three statements had to bind, so they were added to their owning files at the end
of each sequence:

| Rule | File | Says, in short |
|---|---|---|
| R-ARC-09 | `engine/20` | the engine's deciding code does no I/O; organs depend only on the core; dependency direction is tested |
| R-IFC-09 | `engine/22` | every persisted or public format carries a format version; unknown versions are refused by name; released fossils stay readable |
| R-LANG-07 | `concept/12` | every form of the setup file compiles to one canonical plan; the engine reads only the plan; same meaning, same hash |

---

## 13. Risks and fitness functions

### 13.1 Architectural risks

Product risks are `reference/92` §4. These are risks of the design itself.

| Risk | Sign | Mitigation |
|---|---|---|
| **Too much structure for MVP 1.** Twelve crates before the first fossil | slices that only move code | crates are created when first needed (R-REL-02); MVP 1 may start with `core`, `engine` and adapters as modules of fewer crates, as long as L-1 to L-12 hold as module rules and are split before `mvp1-verified` |
| **A leaky port.** A trait that only SQLite or only memory can satisfy | the second implementation needs a core change | every port has its suite from the day of its first implementation (§6); S-4 and S-5 keep a second, fake implementation in tests from MVP 1 |
| **The owner-process simulator weakens replay** | "simulator changed" reports | `Guarantee::Checked` is recorded in the fossil and shown by `why`; results are stored; the check of R-CORE-16 runs every season for such habitats |
| **Old semantics pile up** | many `judge_version`s compiled in | a version is dropped only when the corpus holds no fossil that pins it |
| **The capability wall is bypassed** by a helper that returns promotion bytes | a new public function in the judge runner's crates | L-9 plus the canary test FF-6, which does not depend on reading the code |
| **Telemetry reaches a result** (a timeout used as a score, a retry count used to rank) | a flaky replay | facts and telemetry are different types and different tables (§10.3); FF-10 shuffles timing |
| **Wasmtime upgrades stall** because one old fossil differs | pinned on an old runtime | R-DET-13's check runs in CI on every upgrade pull request; the runner can keep two runtime versions side by side behind `Runner` for a transition |
| **The plan IR hardens too early**, before the language exists | every language idea needs an IR change | the IR is versioned and private; only its hash stability within a version is promised |
| **Stage 1 hides stage 2 bugs** (messages never serialized) | stage 2 fails on first use | from MVP 1 one CI job runs a season with workers as child processes |

### 13.2 Fitness functions

Each is an automated check in CI from the MVP named. Together they are how this document stays true. Spec ids in the
last column are the rules or criteria a check realises or extends.

| # | Check | Fails when | From | Spec |
|---|---|---|---|---|
| FF-1 | **Layering test.** Reads the workspace's dependency graph and asserts L-1, L-3 to L-8, L-11 to L-13 | a crate gains a forbidden dependency | MVP 1 | R-ARC-09 |
| FF-2 | **Forbidden-API and compile-fail tests.** A deny list on rings 1 and 2 (L-2); snippets that must not compile: building a `PromotionCap` outside the judge runner (L-9), ranking a non-survivor (L-10) | deciding code names a clock, a file, a socket, an unordered map; a wall's type can be forged | MVP 1 | INV-1, INV-2, INV-3 |
| FF-3 | **Twice, equal, in separate processes.** A short run, two fresh processes, different hash seeds and thread counts: archives, scorecards, decisions and the fossil file are byte-identical. A third run with another seed differs | hidden state or order | MVP 0 (as AC-M0-08, AC-M0-14), MVP 1 | R-QA-02, AC-DET-01 |
| FF-4 | **Same on every runner; streams independent.** The same golden run on every CI operating system and CPU type available; changing one niche's stream leaves the other niches' children unchanged | platform-dependent math or order; a shared stream | MVP 0, MVP 1 | R-QA-08, AC-DET-02 |
| FF-5 | **Promotion-wall test.** A full search with the vault removed completes and equals the run with it present; the search's loader refuses the split | the search touches promotion data | MVP 0 (AC-M0-05, AC-M0-16), MVP 1 | R-QA-05, INV-2 |
| FF-6 | **Canary.** A unique value is planted in a promotion input. After a run with a proposal, it is searched for in every train-side row, blob, log, prompt and message | anything leaves the judge but a verdict | MVP 1; prompts from MVP 2 | R-SEC-04 |
| FF-7 | **Format round-trip and golden files.** Every format of §8.2: write → read → write gives equal bytes; committed golden files for canonical JSON, `hash_tuple`, the plan, the fossil, each organ state | a canonical form or a hash input changes without a version | MVP 0 (AC-M0-12, the fossil), MVP 1 | R-IFC-09, INV-8 |
| FF-8 | **Replay of old fossils.** A corpus in the repo: at least one fossil per released version, with its blobs. Every one replays at level 2 and, while pinned, level 1. Run on every pull request and on every Wasmtime upgrade | a release breaks an old fossil | MVP 1 | R-DET-12, R-DET-13 |
| FF-9 | **Season replay.** A stored season replays to the same winners from the stores and the decisions log, with no build and, from MVP 2, with the network removed | replay decides something again | MVP 1 | R-QA-06, R-DET-04, INV-6 |
| FF-10 | **Chaos on the job model.** Jobs finish in shuffled order; a worker is killed mid-job; a finish arrives after a re-claim; a job runs twice. Rows equal the calm run | order or timing reaches a result; fencing fails | MVP 1 | R-SCL-01, R-SCL-02 |
| FF-11 | **Conformance suites.** Every implementation of every seam passes its suite (§6) | a new adapter differs from the first | MVP 1, per seam | — |
| FF-12 | **A second habitat adds no engine code.** No engine source outside tests names a game: the check reads every folder, simulator, tag, measure, check and table name from `habitats/` and the template manifest (AC-M1-25, D-95). Gene names go into the template manifest first (D-88) | the engine is shaped around one game | MVP 1 | D-18, R-CORE-13..17 |
| FF-13 | **Sandbox hygiene.** A body that tries each forbidden thing (an extra import, the clock, growing memory, reading the environment) is refused or sees nothing; a worker process has an empty environment and no socket | a wall has a hole | MVP 1; build sandbox MVP 2 | R-DET-07, R-DET-08, R-SEC-02, R-SEC-07 |
| FF-14 | **Organ neutrality and purity.** The organ suite for every organ: `observe` twice and in two processes; an organ with no setup keys changes no byte of a season | an organ leaks state or acts when not asked | MVP 1 | R-ARC-06, INV-7 |
| FF-15 | **Gates before scores.** A candidate failing each kind of gate never appears in a ranking or an archive, at any score | a failed gate becomes a low score | MVP 0 (AC-M0-07), MVP 1 | R-QA-05, INV-3 |
| FF-16 | **Habitat contract.** The habitat suite on every example habitat; a deliberately impure simulator is refused by name of the case | the determinism check weakens | MVP 1 | R-CORE-16, D-20 |
| FF-17 | **Public surface diff.** The body world, the fossil schema, the approval schema, the simulator protocol and the CLI's commands are dumped to files in the repo; a diff without an RFC reference fails | a public interface changes silently | MVP 1 | R-REL-09 |
| FF-18 | **Docs honesty.** Every spec id cited in `docs/`, root files, `rfc/` and `mvp0/README.md` is defined; every relative link resolves | a document cites a rule that does not exist | now | P-1 |

A fitness function is never loosened to pass (R-QA-04). If one cannot be kept, the architecture changes first, in
this document and, where a rule is involved, in the spec.
