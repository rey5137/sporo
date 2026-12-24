# 24 — Determinism and Replay

**Covers:** what Sporo promises about running the same way again, how seeds become streams, what is written down,
the sandbox settings that keep runs deterministic, and how replay works.
**Read when:** anything touches randomness, ordering, hashing, floats, the sandbox settings or replay. Determinism is
the product (INV-1).
**Owns:** `R-DET-*`.

---

## 1. The two promises

Sporo makes two promises, both kept small on purpose (P-4):

1. From the stored files and the decisions log, a season replays to the same winners.
2. A fossil gives the same output for the same input bytes and senses bytes, on machines of the same CPU type with the
   same sandbox settings. On another CPU type this is expected but checked by replay, because Wasmtime does not promise
   the same stack depth everywhere.

Sporo does not promise that asking the AI again gives the same code. That is why AI answers are stored (INV-6).

## 2. Rules

**R-DET-01** `MVP0` **Names by hash.** Every gene set, body, input, senses snapshot, run and AI answer is saved as
canonical bytes and named by its SHA-256 (INV-8). In MVP 0 that means genes, inputs and scores written in a fixed byte
encoding.

**R-DET-02** `MVP0` **One seed, many streams.** `season_seed = hash(project_seed, season_no)`. Each random choice gets
its own stream, made from hash(season seed, purpose, niche, child number) and fed to a ChaCha20 generator (MVP 0 uses
its own SHA-256 counter generator with the same derivation, `docs/code-conventions.md` CC-DET-02). The index is
logical, never the order in which jobs finished. Changing one niche's stream never changes another niche's children.
MVP 0's byte encodings and its generator, SHA-256 in counter mode, are fixed in `mvp0/30` R-M0-16 (D-34). They do not
bind the engine, which starts fresh with ChaCha20 and its own encodings (D-25).
The only exceptions to season-derived streams are MVP 0 input generation (D-49), shuffles from stored match seeds
(R-M0-10) and the project-seeded promotion bootstrap (R-M0-16 promotion key).

**R-DET-03** `MVP0` **No hidden randomness or order.** No global generator, no wall clock, no salted hash (a string
`hash()` in Python), and no dict, set or directory order feeds a result. Third-party search code (pyribs archives and
emitters) always takes a seed derived from the season seed.
In MVP 1 the CLI supplies one time per command. Worker count and completion order affect no fact or result (D-75).
The judge runner is its own process and reads its own time, only to leave out expired promotion rows (D-79).

**R-DET-04** `MVP1` **Every impure choice is written down:** AI answered, refused, failed or came late; a run killed by
the clock. Replay reads these rows and never decides again (`engine/21` decisions table).
Record simulator divergence and run abandonment on the season (D-75).

**R-DET-05** `MVP2` **AI answers are stored first:** written once (the first write wins), then used. The cache key
includes a sample number, so asking twice on purpose can still give two different children.

**R-DET-06** `MVP1` **The wall clock is only a safety switch.** Wasmtime's epoch timer is not deterministic. A run it
stops is an infra error and runs again, at most 3 times; it is never scored. A host out-of-memory error is also an
infra error, not the candidate's fault. After the habitat exhausts D-61 retries the job fails directly.
Record the failure and stop for resume without a second retry budget (D-74).
The simulator adapter owns the retry budget, including during recheck. Exhaustion never implies divergence.
In MVP 1 no command starts the epoch timer: fuel is the only stop for a body (D-100).

**R-DET-07** `MVP1` **Sandbox settings.** Fuel counting (deterministic), NaN canonicalization on, relaxed SIMD off,
copy-on-write memory setup off, and memory minimum = maximum, because `memory.grow` below the maximum may succeed or
fail at random. The settings are hashed into every `run_key` (`engine/21` R-STO-02).

**R-DET-08** `MVP1` **A fixed set of imports.** Rust bodies import nothing. Python bodies built with componentize-py
import WASI through a WASI-Virt layer with everything denied and random fed from the seed, and run with
`PYTHONHASHSEED=0` (D-9). A check refuses any body with other imports.

**R-DET-09** `MVP0` **Same output format everywhere.** The engine writes canonical JSON (RFC 8785) from the typed
output, so `1`, `1.0` and `-0.0` cannot look different. "Same answer" always compares canonical outputs. MVP 0 has no
typed output; its form of this rule is `mvp0/30` R-M0-12.

**R-DET-10** `MVP3` **Pure organ math.** Organs use a pinned pure-Rust math library or fixed-point numbers, so `exp()`
in `temperature` gives the same bits on every machine.

**R-DET-11** `Later` **Live calls are saved as bytes:** each call's input and senses bytes (redacted, with an end date),
not only their hashes. A fossil with `senses_mode = live` can only be replayed from these.

**R-DET-12** `MVP1` **Replay never rebuilds.** It uses the stored WASM file. Rebuilding from source is a separate audit
job.

**R-DET-13** `Later` **Runtime upgrades.** Before Sporo moves to a new Wasmtime version, it replays every live fossil's
saved calls and switches only if every output is the same.

**R-DET-14** `MVP1` **Season replay is per engine version.** A season replays on the engine version that ran it. A
fossil replays across versions (R-IFC-09). Widening the season promise needs an RFC (D-24). A replay compares every
child, score, state and elite it derives with its stored row. It does not look for extra rows, which cannot change the
winners because the state after the season decides them (D-83).

## 3. Acceptance criteria

**AC-DET-01** `MVP0` A run repeated with the same project seed and inputs, in a separate process, gives byte-identical
results (archives, scores, fossil file) (`mvp0/30` AC-M0-08, AC-M0-14).

**AC-DET-02** `MVP0` Changing the stream of one niche leaves every other niche's children unchanged (`mvp0/30`
AC-M0-09).
