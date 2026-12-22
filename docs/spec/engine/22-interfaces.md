# 22 — Interfaces

**Covers:** the body's typed WIT shape, the engine's internal traits, the runtime API in the owner's app, the fossil
file and the owner's approval file.
**Read when:** changing a public interface (body, runtime, fossil, approval), or a trait the engine parts share.
**Owns:** `R-IFC-*`. A change to the body shape, the fossil format or the runtime API needs an RFC (`delivery/61`
R-REL-09).

---

## 1. The body

**R-IFC-01** `MVP1` The body's shape is written in WIT, the interface language of the WASM component model.
`sporo plan wit` makes a typed WIT file from the habitat's input and output types, so no candidate reads or writes
JSON. An `err` result counts as a failed gate. A plain bytes interface stays only as a fallback for unusual habitats
(D-1).

```
// made from the habitat by `sporo plan wit`
package sporo:shop-route@0.1.0;

interface types {
  record order  { id: u32, lat-e6: s32, lon-e6: s32, ready-min: u32 }  // whole numbers, no floats
  record stop   { order-id: u32, driver: u8 }
  record senses { seed: u64, street-weights: list<tuple<u32, u32>> }
  enum gate-fail { cannot-plan, bad-input }
}

world body {
  use types.{order, stop, senses, gate-fail};
  export plan: func(input: list<order>, senses: senses) -> result<list<stop>, gate-fail>;
}
```

**R-IFC-02** `MVP1` The engine turns every output into canonical JSON itself (RFC 8785, no NaN or infinity) before it
hashes or compares it (`engine/24` R-DET-09).

## 2. Engine traits

Inside the engine the parts talk through a few Rust traits. This is a sketch, not final code.

```rust
enum GeneValue { Int(i64), Float(u64 /* exact bits */), Choice(u16),
                 List(Vec<Symbol>), Rules(Vec<Rule>), Code(CodeGene) }
struct CodeGene { lang: Lang, slot: SlotName, source: Hash, origin: Origin }
enum Origin { Seed, Mutate { ai_call: Hash }, Cross { ai_call: Hash }, Sleep }
struct Genome { genes: BTreeMap<GeneName, GeneValue> }   // sorted, so the hash is stable

trait Grower   { fn grow(&self, t: &Template, g: &Genome) -> Result<BodyRef, GrowError>; }
trait Proposer { fn request(&self, req: ProposeReq, budget: &Budget) -> Result<Ticket, Refused>; }  // async
trait Runner   { fn run(&self, body: &BodyRef, input: &[u8], senses: &[u8], lim: Limits) -> RunResult; }
trait JobQueue { fn claim(&self, worker: WorkerId) -> Option<(Job, Attempt)>;
                 fn finish(&self, job: JobKey, attempt: Attempt, result: Hash) -> Result<(), Stale>; }

enum RunResult { Ok { out: Hash, trace: Trace, fuel: u64 }, OutOfFuel, OutOfMemory, Trap(Backtrace),
                 InfraError /* clock kill or host fault: rerun at most 3 times, never scored */ }

trait Gate  { fn check(&self, ctx: &EvalCtx, runs: &[RunRecord]) -> GateResult; }
trait Organ {
    fn plug_points(&self) -> PlugPoints;
    fn senses(&self, state: &OrganState, s: &SeasonCtx) -> Option<SensesPart>;
    fn gates(&self) -> Vec<Box<dyn Gate>>;
    fn policy(&self, state: &OrganState, plan: &mut SeasonPlan);
    fn vary(&self, parents: &[Genome], rng: &mut Stream) -> Vec<Genome>;
    fn observe(&self, old: &OrganState, r: &SeasonResults) -> OrganState;   // pure: saved as a blob
}
```

**R-IFC-03** `MVP1` Genes are held in path byte order (D-71) and floats as exact bits, so a genome's hash is stable.

**R-IFC-04** `MVP1` `OutOfFuel`, `OutOfMemory` and `Trap` are the candidate's fault and fail a gate. `InfraError` is
never scored: it is rerun at most 3 times (`engine/24` R-DET-06).

## 3. The runtime (Later)

The owner's app sees only the runtime: Rust first, then Python through wasmtime-py.

```rust
let rt = sporo::Runtime::open("fossils/", OWNER_PUBLIC_KEY)?;  // checks the signed approval and its sequence number
let stops = rt.plan(&orders)?;                // typed; the runtime builds the senses
rt.report_outcome(call_id, outcome);           // outcome feed for trail and metabolism
rt.feed_rumor(signed_rumor);                   // only with herd
```

**R-IFC-05** `Later` If the live fossil fails a call, the runtime uses the previous fossil, then the baseline, and logs
it (D-10). When a new signed approval file appears, the runtime loads it; it refuses a lower sequence number.

**R-IFC-06** `Later` The runtime stores each call's input and senses bytes (redacted, with an end date), not only their
hashes (`engine/24` R-DET-11).

## 4. The fossil file

**R-IFC-07** `MVP1` A fossil is one small TOML file in git. Big files sit in the blob store, named by hash. The MVP 0
form is `mvp0/30` R-M0-08.

```toml
[fossil]
format = 1                       # layout version (RFC 0001); the engine's own sequence is set in MVP 1
id = "route-2026-12-20-a3f9"
plan = "sha256:9c1e..."
genome = "sha256:51b0..."
body = "sha256:e77d..."          # the WASM file
sources = ["sha256:0a4c..."]     # AI-written code genes, if any
senses_mode = "frozen"           # or "live": which senses the app gives it
senses_snapshot = "sha256:4f2a..."
season_seed = "0x5d1c..."
parents = ["route-2026-12-17-77b2"]

[pins]
sporo = "0.3.1"
sandbox_settings = "sha256:b2e8..."   # fuel, memory, float settings
runtime_tested = "wasmtime <version>"
toolchain = "rust-1.xx@sha256:..."     # container image digest

[score]
gates = "all pass"
late_orders = 2
minutes_driven = 418
baseline_or_tools = { late_orders = 3, minutes_driven = 431 }
promotion_test = { vs_live = "pass", vs_baseline = "pass" }

[signature]
engine = "minisign-ed25519:..."
```

The numbers are made up, to show the shape only. An `id` is made from logical values (the season, a hash), never from
the wall clock, so the same run writes the same file (INV-1). The `[signature]` table comes with signing (`Later`,
`delivery/62` R-RDM-04).

## 5. The approval file (Later)

**R-IFC-08** `Later` The owner's yes is a separate small file that signs (bundle hash, environment, sequence number,
valid-until date) with the owner's key (D-3). A rollback is a new approval with a higher sequence number that points
to the old fossil (`engine/25` R-SEC-05).

## 6. Format versions

**R-IFC-09** `MVP1` **Every persisted or public format carries its own format version:** the fossil file, the
approval file, a template's manifest, the compiled plan, an organ's saved state, the stores' layout, the simulator manifest, the project file and the simulator protocol
(D-64, D-65). A reader
refuses a version it does not know and names it. A fossil file is never rewritten: a later engine still reads and
replays every fossil format a release has written, and a suite of old fossils proves it (`engine/24` R-DET-12,
R-DET-13).
