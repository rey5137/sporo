# 26 — Scaling

**Covers:** the three stages from one process to many machines, and the rules that keep jobs safe when they are spread
out.
**Read when:** working on the job queue, workers, or anything that writes results concurrently.
**Owns:** `R-SCL-*`.

---

## 1. Stages

The same job model works at every size. Behind one `JobQueue` interface (`engine/22` §2), the queue moves from memory to
Postgres when Sporo needs more than one machine.

| Stage | Setup | Queue and stores | Good for |
|---|---|---|---|
| 1. One process | scheduler plus a thread pool | queue in memory; SQLite; blob folder | MVP 1 and 2, learning, the examples |
| 2. One machine, many processes | scheduler sends jobs to worker processes over pipes | same; only the scheduler writes to SQLite (one writer at a time) | one owner running nightly seasons, stronger walls |
| 3. Many machines (Later) | stateless build and test workers; no leader | Postgres claims jobs with `SELECT ... FOR UPDATE SKIP LOCKED`; S3-compatible blobs | big populations or many projects |

## 2. Job safety

**R-SCL-01** `MVP1` **Fenced finishing.** Each claim raises the job's `attempt` number. The driver finishes worker jobs only with
`UPDATE ... WHERE job_key = ? AND attempt = ?`, so a slow worker that wakes late cannot overwrite a newer attempt.
After a restart the first claim exceeds the highest attempt logged for that job in its season (D-75).

**R-SCL-02** `MVP1` **Write once.** Results and AI answers use insert-if-missing: the first write wins, and a job done
twice cannot leave two different answers. For every fact kind, inserting the same key, primary blob hash and
payload again succeeds. A different blob hash or payload for that key returns a conflict and leaves the
original row unchanged. Stop the drive on conflict without a candidate failure or infrastructure decision.
For D-77, compare each case key's result bytes within and across batches under the writer lock. Repeating
identical bytes succeeds. Any difference aborts publication of the entire batch and its index.

**R-SCL-03** `MVP2` **Money is reserved with the claim.** The AI budget is reserved in the same transaction that claims
an AI job, so two workers cannot spend it twice.

**R-SCL-04** `MVP1` **Big jobs.** One job is one child through all its test stages, because a smoke run takes less time
than a trip to the database. Run smoke and remaining cases in batches. Save results by case key (D-74).
The driver alone loads inputs and cached work, claims, saves incoming batches and finishes jobs. Equal
genomes wait for reuse. Threads grow, simulate and judge. Stop dispatch on error, drain running work and
report the first failed job in plan order. Release claims on panic (D-75).

**R-SCL-05** `MVP2` **Warm build workers.** Code-road builds are the real bottleneck. Build workers keep the vendored
libraries prebuilt, and each season has a build cap.

**R-SCL-06** `MVP1` **Compiled code is cached per machine type,** keyed by the Wasmtime version and the CPU.

## 3. Size check

A rough estimate for stage 1: 1 000 children × 200 inputs × 20 ms is about 67 CPU-minutes, so about 5 minutes on 16
cores. It must be measured, because turning off copy-on-write memory setup makes each fresh sandbox slower. Measuring it
is an MVP 1 exit item (D-40).

`herd` does not scale the engine. It runs between the owner's devices, next to the runtime; rumors reach the engine
through the outcome feed.
