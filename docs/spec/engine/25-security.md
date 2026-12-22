# 25 — Security

**Covers:** what Sporo trusts, the walls from the build sandbox to the owner's approval, secrets and privacy.
**Read when:** touching the sandboxes, the judge's promotion runner, signing, AI prompts or stored user data.
**Owns:** `R-SEC-*`.

---

## 1. Trust

Sporo trusts only its own engine, its organs and the owner's keys. Everything else is treated as an attacker until it
passes a gate. The sandbox is never the only wall: Wasmtime has had a critical bug that let a module read and write
memory outside its own space (CVE-2023-26489).

| Thing | Trusted? | How Sporo handles it |
|---|---|---|
| AI answers | no | only as source text for the build sandbox; the AI has no tools and sees no secrets |
| Candidate code | no | runs only in engine workers, never in the owner's app before a yes; output checked against the output type |
| Real customer data | no | redacted before storage; AI prompts get only schema-shaped or made-up examples |
| Build logs and outputs | no | cut short and quoted when fed to the AI; lowers, but cannot remove, the risk of steering the AI |
| Pain text | partly | a known author, a quota per author, an end date and the owner's confirm |
| Herd rumors | no | only from enrolled devices; signed, replay-protected, one vote per person, one cap on all rumors |
| Owner approvals | yes | signed with the owner's key on the owner's device |

## 2. The walls, outside in

**R-SEC-01** `MVP2` **Build sandbox.** A microVM such as gVisor or Firecracker, not only a container, because a
container shares the host kernel (D-8). No network, a read-only file system, hard limits, and only a fixed set of
prebuilt, vendored libraries; proc macros and build scripts are allowed only inside that set. A Python build runs the
module's imports, so it is treated as running untrusted code.

**R-SEC-02** `MVP1` **Run sandbox.** Wasmtime with the fixed import set (`engine/24` R-DET-08), fuel and memory limits.
Workers have no network or database password. The scheduler checks their results. MVP 1 uses a pool of worker
threads (D-59). From stage 2 (`MVP2`), each worker runs in a separate process and sends results over a pipe.

**R-SEC-03** `MVP1` Compiled machine code is never loaded from a place others can write, because Wasmtime's
`Module::deserialize` is unsafe with bad bytes.

**R-SEC-04** `MVP0` **The judge** runs the promotion set with its own private runner (a separate process from MVP 1,
D-59). Its rows and outputs stay in the vault, where only a holder of `PromotionCap` can read them. Only a verdict,
totals, hashes or an error category leave (INV-2, D-79). The promotion set is refreshed from new
inputs and never shown to the AI. In MVP 0 the wall is a code path: the search's loader cannot open `data/promotion/`,
and tests prove it (`mvp0/30` AC-M0-05, AC-M0-15, AC-M0-16).

**R-SEC-05** `Later` **Approval chain.** The runtime has the owner's public key built in. It runs a bundle only if an
approval signs (bundle hash, environment, sequence number, valid-until date), and it refuses a lower sequence number,
so an old fossil cannot be slipped back in. A rollback is a new approval with a higher number. The engine's signing key
lives in a separate signer process. A second recovery key is kept offline, because minisign cannot revoke a key.

**R-SEC-06** `MVP1` **No live/test difference.** Live and replay inputs have exactly the same format, so a candidate
cannot tell when it is live.

**R-SEC-07** `MVP2` **Secrets.** The AI key lives only in the proposer process. Build and run sandboxes get no
environment variables.

**R-SEC-08** `MVP1` **Privacy.** Redact saved inputs and call logs. Record `expires_at` and delete expired data by
mark and sweep (`engine/21` R-STO-04, R-STO-05). `Later` Encrypt saved inputs and call logs at rest.

**R-SEC-09** `MVP1` **The owner's simulator is trusted but contained.** It is the owner's code, so it runs outside the
run sandbox (D-29), but the worker starts it with an empty environment, a per-role scratch directory as its working directory (`{dir}` is passed in argv) and no
secrets, and
it receives only a candidate's canonical output, never candidate code. It never sees which split an input is in; the
judge starts its own instance for the promotion set (INV-2).

The last wall is the owner's yes. Even if every other wall fails, new code reaches the owner's app only after a signed
approval (INV-4).

## 3. Carried risks and defaults

Prompt injection through data can be reduced, not removed; it is a risk Sporo carries (D-41). A lost owner key is not
recovered, and only the owner's key enrolls devices (D-42). Every saved real input has an end date and can be deleted
by its hash; deletion rules per country get a legal check before the first real user (D-43).
