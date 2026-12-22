# 21 — Data and Storage

**Covers:** the metadata database's tables, the blob store, how keys are made, cleanup, and end dates.
**Read when:** adding a table or column, changing a key, or touching cleanup.
**Owns:** `R-STO-*`. From MVP 1; MVP 0 keeps TOML files in git (`mvp0/30`).

---

## 1. Two stores

The **metadata database** holds small facts (SQLite at first, Postgres later). The **blob store** holds big things,
each a file named by the SHA-256 of its bytes (a local folder at first, S3-compatible storage later).

| Table | One row is | Main fields |
|---|---|---|
| plans | one compiled setup file | plan_hash, body_plan_hash, baseline_document_hash, score_plan_hash |
| genomes | one set of genes | genome_hash, genes (canonical JSON) |
| builds | one compile | build_key, toolchain_id, body_hash, status, log_hash |
| candidates | one program in a season (family tree only) | cand_id, genome_hash, body_hash, season, niche, parent_ids |
| runs | one body on one input | run_key, output_hash, fuel, result kind, trace_hash |
| results | one ordered batch of results (D-77) | batch hash, group id, ordered case row hashes, blob hash, producing runs |
| result_groups | what one output's results share (D-77) | group id, run output hash, simulator id, simulator settings hash |
| result_index | one position per distinct case in a live batch (D-21, D-77) | group id, raw case row hash, batch, position |
| scores | one body scored on one input set | run set hash, judge_version, score_plan_hash, gate results, score vector |
| elites | one place in a niche's best list | niche, season, rank, cand_id |
| seasons | immutable start of a round | season_no, seed, plan_hash, inputset_hash, senses_hash, organ_state_hash |
| season_progress | current step | season_id, state |
| season_states | archives after observation | season_id, state_hash |
| decisions | one choice that is not pure | season, kind (AI ok, refused, failed, late; infra retry), subject, result |
| jobs | one unit of work | job_key, kind, state, attempt, lease_until, result_hash |
| promotion_tests | one promotion test run (D-23) | candidate, promotion set hash, test settings hash, verdict |
| ai_calls | one AI request | prompt_hash, sample_no, model, params, response_hash, tokens, cost |
| budget | money and CPU spent | scope (night, month), limit, used |
| inputs | one saved input | input_hash, row blob hash, origin, day, niche, split, expires_at |
| calls | one live call in the app | input_hash, senses_hash, fossil_id, output_hash, expires_at |
| pains | one complaint test | pain_id, author, text, input_hash, check, status, expires_at |
| fossils | one frozen winner | fossil_id, cand_id, bundle_hash, blob hashes (D-82), engine_signature (empty until signing), state |
| deployments | one signed approval | env, fossil_id, seq, not_after, owner_signature |
| devices | one enrolled device (for `herd`) | device_key, person, enrolled_by, revoked_at |
| events | one line of the audit log | time, actor, kind, payload_hash |

In format 1, `seasons.organ_state_hash` directly references the starting `niches` blob by SHA-256 (D-73).
Current elites link to the resulting season state (D-74).

## 2. Rules

**R-STO-01** `MVP1` **Rows are never edited,** except status fields and the separate progress record (D-74). A new fact is a new row. From scaling stage 3 only
the scheduler holds write access, so a broken worker cannot change rows (`engine/26`).
Group rows are immutable. The case index is derived and lasts only as long as its batch (D-77).
Season rows carry their run id. Progress may also become terminal through abandonment (D-75).

**R-STO-02** `MVP1` **Keys are hashes of exactly what decides the result.** `run_key` = hash(body_hash, input_hash,
senses_hash, sandbox settings hash, runtime version). A score is keyed by its run set, MeasureId, score plan and
judge version (D-74). The run set records both output hashes, input set hash, SimId and settings hash (D-77).
So an elite that lives on into the next season is not run again, and changing a `thrive` weight re-scores without
re-running.

**R-STO-03** `MVP1` **Blob first, row second.** A blob is written before the row that points to it.
For each smoke or remaining batch, verify existing blobs and reuse them. Write and sync all new
temporary files, rename them, then sync the directory once. Only after the blobs are durable may
one transaction publish the batch fact, its producer links and its case index. Under the writer lock, verify each distinct primary, shared
and referenced blob once before inserting any row. An identical repeat succeeds. A different value
for the same key is a conflict and rolls back the whole transaction. Unreferenced blobs follow
R-STO-04. An empty batch does nothing.

**R-STO-04** `MVP1` **Cleanup is mark and sweep.** Start from the roots (live and proposed fossils, confirmed pains,
current elites, pinned seasons and unexpired inputs), keep everything they reach, and delete the rest only after
a grace period of some hours.
A season with a stored row and progress other than `closed` or `abandoned` is open. While any season is open, also keep every
season, state after a season, candidate, genome, plan, run, result, units, score, elite and build fact across
all runs, including every blob these facts reference (D-74). This leaves pins unchanged. After the last
season closes or is abandoned, use the ordinary roots alone. Abandonment retires the run's Current elites.
Retain each divergence record blob as long as its season is retained (D-75).
Runs, units and scores reach result batches. Saving units or a score again adds its current sources (D-77).
Retain their case blobs too. Remove only the collected batch's index entries in the collection transaction. A case
key is missing only after its last batch goes away.
A proposed or live fossil keeps its run's whole history: the candidate, every body run and score of the run's seasons,
the state after each season and every blob it names (D-82).
Promotion rows are vault files. Sweep them there after their end date and the grace period. A shared copy from an
older store is an orphan. Never sweep a test output (D-79).

**R-STO-05** `MVP1` **Real data has an end date.** Real inputs, calls and pains carry a finite `expires_at`.
Replay works until that date. Imported and simulator inputs also require `expires_at` but use `i64::MAX` for no end
date (D-70).
A fossil's saved calls are kept at least as long as the fossil is live.

**R-STO-06** `MVP1` Every input row records its split, train or promotion, when saved. The split of a case and of
each of its units is fixed for life, including across cases. A unit id always carries the same tags. Retain the
ownership records and the digest of each unit's tags after input expiry.
Import a file atomically. Refuse a changed case, a split change or a row that disagrees with the requested split.
An identical case in the same split is a no-op (D-70, INV-2).

**R-STO-07** `MVP1` **Simulator results have their own key.** `result_key` = hash(run output hash, case row hash,
simulator id, simulator settings hash). D-66 defines both simulator hashes. The store finds a case by these four fields
and derives the key when it is needed (D-77). Reuse each case independently of batch size or
input set. The run set determines the ordered keys for baseline and child (D-77), so a changed simulator
re-scores without re-running a body (D-21).

**R-STO-08** `MVP1` **Every promotion test is counted.** A `promotion_tests` row records each test run against a
promotion set: candidate, set hash, test settings and verdict. Promotion rows and outputs live in `.sporo/vault/`,
which only the judge process can read (D-23, R-SEC-04). Before the test a claim stores its key and frozen inputs, spends
the set and closes the run to seasons, stages and abandonment. Only the same key may finish or repeat it (D-79).
