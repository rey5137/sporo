# Sporo — Architecture

**Covers:** how Sporo is built: its parts, their boundaries, the code layout, the flows, the seams that let it grow,
and the checks that keep the design honest.
**Read when:** you add an engine part, a crate, a store, an organ, a format, or anything that crosses a process.
**Status:** design, not rules. The spec tree (`docs/spec/`) says *what* Sporo does and owns every binding rule. This
document says *how*, and cites spec ids instead of repeating them. If the two disagree, the spec wins (P-1) and this
document is fixed.

MVP 0 is a Python test and stays lean (`mvp0/30`, P-2). Most of this document describes the Rust engine from MVP 1.
Nothing here asks MVP 0 to build engine machinery; §4.4 only shows how its modules map onto the same ideas.

---

## Map

| § | Topic | File |
|---|---|---|
| 1 | Goals, constraints, quality attributes, non-goals | this file |
| 2 | System context, containers, trust boundaries | this file |
| 3 | Domain model: types, identities, state machines | [`01-model-and-code.md`](01-model-and-code.md) |
| 4 | Code structure: crates, dependency direction, layering rules, the MVP 0 mapping | [`01-model-and-code.md`](01-model-and-code.md) |
| 5 | Key flows | [`02-flows-and-determinism.md`](02-flows-and-determinism.md) |
| 6 | Extension seams | [`03-extension-seams.md`](03-extension-seams.md) |
| 7 | Determinism architecture | [`02-flows-and-determinism.md`](02-flows-and-determinism.md) |
| 8 | Data and formats, versioning, compatibility | [`04-data-security-operations.md`](04-data-security-operations.md) |
| 9 | Security architecture | [`04-data-security-operations.md`](04-data-security-operations.md) |
| 10 | Deployment, scaling, observability | [`04-data-security-operations.md`](04-data-security-operations.md) |
| 11 | Evolution roadmap | [`05-evolution-and-decisions.md`](05-evolution-and-decisions.md) |
| 12 | Architecture decisions and open questions | [`05-evolution-and-decisions.md`](05-evolution-and-decisions.md) |
| 13 | Risks and fitness functions | [`05-evolution-and-decisions.md`](05-evolution-and-decisions.md) |

Labels used only in this document: `ARCH-n` architecture decision (§12), `L-n` layering rule (§4.3), `S-n` seam
(§6), `FF-n` fitness function (§13), `PQ-x` proposed question (§12.3). They are not spec ids. A `PQ-x` becomes a
`Q-n` only if the maintainer takes it into `reference/92`.

---

## 1. Goals, constraints, quality attributes

### 1.1 What the architecture must deliver

1. Every feature of the spec has a home: all MVPs and the Later organs (`SPEC.md` §4, `concept/11` §1).
2. Each MVP adds parts. It does not rewrite earlier ones (§11).
3. The eight invariants hold by construction where possible, and by an automated check where not (§13).
4. A game designer who can code gets a first fossil cheaply (P-8): one binary, no server, no account, no database
   to set up.

### 1.2 Quality attributes and how each shapes the design

| Attribute | Source | What it forces |
|---|---|---|
| **Determinism** | INV-1, P-4, `engine/24` | A pure core with no I/O (§4, ARCH-1). One module makes every seed (§7.1). One module makes every canonical byte (§3.3). Each season step is a pure function of stored facts (ARCH-3). Every impure fact is written down before it is used (§7.2). Replay is the same code with recorded ports (ARCH-9). |
| **Safety walls** | INV-2, INV-4, INV-6, `engine/25` | Each wall is a process boundary plus a compile-time boundary (§9). The promotion split is opened only with a capability that one binary holds (ARCH-5). Secrets live in single-purpose processes. Only signed bytes cross into the owner's app. |
| **Cost** | `engine/27`, `engine/26` | Everything is found by hash and never done twice (INV-8). Staged tests stop early (R-SEA-05). The parameter road never compiles (R-ARC-02). AI is off the critical path (R-AI-03). One job carries one child through every stage (R-SCL-04). |
| **Simple for audience 1** | P-8, D-16, `SPEC.md` §0 | Stage 1 is one binary and one project folder (§10.1). The habitat adapter is the first seam designed, not the last (§6.3). Errors name the line and a code (R-LANG-06). No part needs a network before MVP 2. |
| **Able to change** | P-2, P-5 | Nine seams, each a trait with a conformance suite (§6). One plan between every front-end and the engine (ARCH-2). Every stored format carries a version (ARCH-8). |
| **Explainable** | P-6, R-ARC-04, R-ARC-08 | Lineage and a host-recorded trace are part of the data model, not logs (§3, §10.3). |
| **Small promises** | P-4 | The architecture separates what is *promised* (replay from stored files) from what is *checked* (another CPU type, an owner's own process) and says which is which in every flow. |

### 1.3 Constraints

| Constraint | Source |
|---|---|
| MVP 0 is Python and shares no code with the engine | D-14, `mvp0/30` |
| The engine is Rust with Wasmtime; SHA-256, ChaCha20, minisign, SQLite then Postgres | `engine/20` §5 |
| Organs are compiled in, never loaded at run time | R-ARC-06 |
| Nothing for a later MVP is scaffolded early | R-REL-02, P-2 |
| A public interface changes only through an RFC | R-REL-09 |
| The owner is a developer; nothing assumes an owner who cannot code | `SPEC.md` §0 |
| The repo is public; fossils are committed by a person | R-REL-07 |

R-REL-02 limits this document too. A crate, trait or table named here for a later MVP is a *reserved place*, not
work. It is created in the MVP that needs it (§11).

### 1.4 Non-goals

- **No live self-change.** No path lets the engine change what runs in the owner's app without a signed approval
  (R-RDM-02, INV-4).
- **No plugin loading.** No dynamic organs, no scripting inside the engine (R-ARC-06).
- **No general solver.** Sporo does not replace an ordinary solver where one is strong (P-7).
- **No promise that the AI repeats itself.** Only stored answers replay (INV-6).
- **No hosted service.** Stage 3 is a deployment an owner runs, not a product Sporo operates.
- **No shared code between `mvp0/` and the engine.** They share concepts and, where useful, test vectors (ARCH-10).
- **No multi-tenant isolation inside one engine.** One engine serves one owner's projects. Many owners means many
  engines.

---

## 2. System context and containers

### 2.1 Context

```
                 writes                          reads, says yes
   +---------+   setup file, simulator,   +-----------------------+
   |  Owner  |-- measures, baseline ----->|       Sporo           |
   | (a dev) |<-- why, diff, debug, ------|  CLI + engine + stores|
   +---------+    fossil, inbox           +-----------------------+
        |                                     |             ^
        | commits fossil, signs approval      | prompts     | source text (untrusted)
        v                                     v             |
   +---------+                            +-----------------------+
   |   git   |                            |   AI provider (MVP 2) |
   +---------+                            +-----------------------+
        |
        | fossil + signed approval (Later)
        v
   +-------------------------------+        +----------------------+
   | Owner's app + Sporo runtime   |<------>| Real users           |
   +-------------------------------+        +----------------------+
        | redacted samples, outcomes, rumors (Later)
        +----------------------------------> engine (shadow, outcome feed)
```

Sporo ships no game and no model of the owner's world (`concept/10` §6). The simulator is the owner's code and sits
on the owner's side of this picture, even when the engine runs it.

### 2.2 Containers

A container is something that runs as its own process, or a store. At stage 1 several of them share one process
(§10.1). The boundaries below are the ones that become real processes as the walls come in.

```
 OWNER SIDE                         ENGINE SIDE (trusted: engine, organs)
+-----------------+     +--------------------------------------------------------------+
| sporo CLI       |     |  Scheduler  (the center, R-SEA-01)                           |
| run why diff    |---->|   season driver | job planner | breeder | organ host         |
| debug replay    |     |   archive      | result checker | replay driver              |
| step approve .. |     +-----+-----------+-----------+-----------+----------+---------+
+-----------------+           | jobs      | jobs      | proposals | requests | sign
        |                     v           v           v           v          v
        |              +-----------+ +---------+ +---------+ +---------+ +--------+
        |              | Worker    | | Build   | | Judge   | | Proposer| | Signer |
        |              | run       | | worker  | | private | | AI key  | | engine |
        |              | sandbox   | | microVM | | runner  | | budget  | | key    |
        |              | (Wasmtime)| | (MVP 2) | |promotion| | (MVP 2) | | (Later)|
        |              +-----+-----+ +----+----+ +----+----+ +----+----+ +---+----+
        |                    |            |           |           |          |
        |      UNTRUSTED     v            v           |           v          |
        |              +-----------+ +---------+      |      +---------+     |
        |              | candidate | | AI-made |      |      | AI      |     |
        |              | body      | | source  |      |      | provider|     |
        |              | simulator | +---------+      |      +---------+     |
        |              +-----------+                  |                      |
        |                                             |                      |
        |   STORES (read and written by hash, R-ARC-01)                      |
        |  +-------------+ +------------+ +------------------+ +----------+  |
        +->| Metadata DB | | Blob store | | Promotion vault  | | Fossil   |<-+
           | + decisions | | by SHA-256 | | (judge only)     | | registry |
           +-------------+ +------------+ +------------------+ | (git)    |
                                                               +----+-----+
 LIVE SIDE (Later)                                                  |
+------------------------------------------------------+   fossil + approval
| Owner's app                                          |<-----------+
|  +------------------------------------------------+  |
|  | Sporo runtime: verify, run live fossil,        |  |---- redacted samples, outcomes --> Scheduler
|  | fallback, runtime hooks, call log              |  |
|  +------------------------------------------------+  |
+------------------------------------------------------+
```

| Container | Job | Trust | First MVP | Spec |
|---|---|---|---|---|
| CLI | the owner's only door; also the composition root that wires everything | owner's | 1 | `engine/20` §4 |
| Scheduler | drives the season state machine, plans jobs, breeds, hosts organs, checks worker results, owns writes | trusted | 1 | `engine/23`, `engine/26` |
| Worker | runs one child through its stages in the run sandbox | trusted host, untrusted guest | 1 | R-SEC-02 |
| Build worker | compiles code genes in a microVM | trusted host, untrusted guest | 2 | R-SEC-01 |
| Judge private runner | the only reader of the promotion split; returns pass or fail and totals | trusted, isolated | 1 (code path), 2 (process) | R-SEC-04 |
| Proposer | the only holder of the AI key; reserves budget, stores answers first | trusted, isolated | 2 | `engine/27` |
| Signer | the only holder of the engine's signing key | trusted, isolated | Later | R-SEC-05 |
| Runtime | a library in the owner's app; loads only approved fossils | owner's app | Later | `engine/22` §3 |
| Metadata DB | small facts and the decisions log | store | 1 | `engine/21` |
| Blob store | big things, named by hash | store | 1 | `engine/21` |
| Promotion vault | promotion inputs and outputs; a part of the blob store only the judge can open | store, walled | 1 | INV-2 |
| Fossil registry | fossil files in git | store, public | 1 | R-IFC-07 |

The judge has two halves. Its scoring half is a pure library the scheduler and workers call on train data. Its
private runner is the only code that can open the promotion vault (§9.2).

### 2.3 Trust boundaries

Six boundaries. Each is listed with what may cross it; §9 maps each to a process and a key.

| # | Boundary | Crosses inward | Crosses outward |
|---|---|---|---|
| B1 | Owner ↔ engine | setup file, simulator, measures, baseline, pains, approvals | reports, fossil files, inbox questions |
| B2 | Engine ↔ candidate (run sandbox) | input bytes, senses bytes, limits | typed output or a gate failure, the host-recorded trace, fuel used |
| B3 | Engine ↔ build sandbox | source text, pinned toolchain, vendored libraries | a WASM file, a build log (untrusted) |
| B4 | Search ↔ promotion (the judge) | a candidate's body, the score plan | pass or fail, totals; never an output, never an input |
| B5 | Engine ↔ AI provider | prompts built from schema-shaped or made-up examples | source text (untrusted), token counts |
| B6 | Engine ↔ owner's app | a fossil and a signed approval | redacted call samples, outcomes, signed rumors |

Two things never cross any boundary: a secret into a sandbox (R-SEC-07), and unapproved code into the owner's app
(INV-4).
