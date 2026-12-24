# 31 — MVP 1: the Rust Engine

**Covers:** the engine, its two habitats, the MVP 1 form of the general rules and the acceptance criteria.
**Read when:** building the Rust engine, the Python SDK, a habitat or a setup file for MVP 1.
**Owns:** `R-M1-*`, `AC-M1-*` (D-57). Slices are in `docs/plan/mvp-plan.md` §2.

## 1. Scope

Can the same engine tune numbers in two games through the owner's simulator contract? The first game keeps
MVP 0's card setup. The second is an economy (D-18). Each compares one proposal with its own baseline on held-out
inputs. The economy tests whether the engine handles a second kind of problem. The owner still has to playtest
and approve any change (INV-4). MVP 1 has no AI, live fossil, signing or runtime.

## 2. Layout

The rings and their allowed dependencies are in `docs/architecture/01-model-and-code.md` §4.1.

```
engine/                        Cargo workspace and Cargo.lock
  sporo-core                   types, hashes, streams and ports
  sporo-plan                   TOML, checks, plan IR and language Level 1
  sporo-organs                 built-in organs
  sporo-judge                  gates, scoring, ranking and paired test
  sporo-engine                 season driver, replay and inspection
  sporo-store-sqlite           metadata and decisions
  sporo-store-fs               blobs and the private vault
  sporo-queue-mem              jobs
  sporo-sandbox                Wasmtime
  sporo-habitat                simulator and measure protocol
  sporo-grow                   templates and parameters
  sporo-body-sdk               guest kit
  sporo-conformance            shared port tests
  sporo                        CLI
  sporo-worker                 worker loop in the CLI's thread pool
  sporo-judge-runner           private binary
  sporo-promotion-cap          key to promotion rows and the vault
  templates/number-tuning/     source and pinned .wasm
sdk/python/                    sporo-sim
habitats/locm/                 wrapper, cases, measures and baseline
habitats/economy/              second simulator, cases, measures and baseline
examples/                      cardgame.toml, cardgame_short.toml, cardgame_wide.toml, cardgame_long.toml, economy.toml and language Level 1 equivalents
```

## 3. Engine rules

**R-M1-01** `MVP1` **Plan and protocol.** RFC 0002 fixes one rule for finding the manifest named by `simulate` (D-65).
Neither the working directory nor the environment selects it. Hash its bytes into the plan. The protocol v1
handshake reports the language, its version and the SDK version (R-CORE-19). Send seeds as strings. Do the same for
integers outside the safe range for binary64. Parse floats with correct rounding and re-canonicalize replies before
comparison or hashing. The Python SDK provides the case loop, canonical output and measure helpers.

**R-M1-02** `MVP1` **Units and measures.** A case names its units. Each unit carries its tags. A match can name
two decks of different styles. The owner's `summarize` turns case results into stored unit records. The owner's
`measure` turns a selection of records into one number. A measure has a scope (`all` or `niche`) and a kind
(`records` or `output`, D-67). Compile its scope and unit tag into the score plan.
`[niches] by` selects a unit tag. Hash measure files separately as MeasureId and include it in the score key and
fossil (D-56). Habitats register named checks, including `increasing` where needed. A `must` line may also compare
a measure with a threshold. Only the judge scores survivors.
Apply `judging.summarize_input` to train, habitat check and promotion (D-78). Omission keeps the entire input
and previous MeasureId. A list selects those top-level fields and enters MeasureId. An empty list sends {}.

**R-M1-03** `MVP1` **Inputs and promotion.** Import JSONL with `sporo inputs import --split`. A case or unit
belongs to one split for life. Import MVP 0's promotion log as spent and generate a fresh LOCM promotion set.
The plan check refuses fewer than 20 paired units per stratum or fewer than 60 in total on the promotion set.
Check counts without giving the search access to promotion cases. After the last season compare the run's one
proposal with the baseline only. The engine draws 10 000 paired resamples within strata and sends the same index
vectors for both sides. Recompute all lines and the whole score each time. Require the one-sided 95% lower bound
(5th percentile) to exceed 0.05 (D-35). Keep the matrix of resample results in the vault. Every test counts.
Only an identical test key may repeat a test. No tested run accepts more seasons (D-60).
The set is every fresh promotion input. Import refuses new spent rows, and the set skips stored ones. Claim it in
the store before playing its first case. The claim spends the set and closes the run even if the test does not
finish (D-79). Before the claim, and before the first season, refuse a set that no simulator request can carry (D-99).

**R-M1-04** `MVP1` **Search defaults.** An item is the first two parsed gene path segments (D-71).
Draws visit items and genes in byte order. Use MVP 0's archive shape, birth order and parent draws (R-M0-06, D-51).
Use ten cells per niche by number of changed items, counting a creature once for cards. Smaller means fewer
changed items, then the smaller genome hash breaks a tie. Freeze parents for the season. Visit niches in name
order and children by number. Start with the baseline, then fresh mutations of it. In later seasons the last two
children per niche are fresh. Breed the others from the top 20% by default. Keep each item's genes together in
mixing. Use the separate D-58 streams. For each mutation draw a direction. Draw the step uniformly from
`1..=S`, with `S = clamp(range·mutate_step_pct/100, 1, 2^32 - 1)` in signed 128-bit integer arithmetic (D-73).
Without the optional `mutate_step_pct`, `S` uses `mutate_pct` (D-90).
Clamp to the bounds and keep the slot even if unchanged. Save parents in draw order. Offer each child only
to its birth niche in child order. Use cell `min(changed * 10 / baseline_items, 9)`. Without declared niches
use one unnamed archive scored overall. Propose the best overall elite across niches.

**R-M1-05** `MVP1` **Run.** Run the baseline as a genome through the same template, sandbox, simulator and
judge as the children. Workers run in a thread pool sized by `--workers N`, or by default from the measured sizes
(D-85).
Apply D-75 for checks, restarts, reporting and `sporo run abandon`. A timeout is an infrastructure failure (D-61). For promotion spawn
`sporo-judge-runner` with its own simulator working directory and sole access to promotion inputs and the vault.
Ask it to check the set before the first season and to test the best candidate after the last (D-79).
Search writes only to `.sporo/`. The fossil step may also write a proposed fossil (D-82). A person commits the proposal.

**R-M1-06** `MVP1` **Economy.** Simulate Particle Clicker from its rules and published numbers, by the design in RFC 0002
§10 (D-88). The baseline is the published numbers. Pass the pilot on train and tuning data. Then freeze the player model,
measures, targets, gates, baseline and promotion generator with their hashes in one commit before the first economy
search. Use cohorts stratified by player type: 3 000 promotion players, or 9 000 if the pilot's σ is above 1, subject to
R-M1-03. Report the baseline's raw measures, and on a scratch set the frozen heuristic, N and the best of N random genomes
with the same budget.

**R-M1-07** `MVP1` **Fossil.** RFC 0003 fixes the engine format, the bundle and their commands (D-80 to D-82). Identify a
fossil by content. Record SimId, MeasureId, `guarantee = "checked"`, the template hash, pins, engine version and
format version. Distinguish the engine format from MVP 0's `format = 1`. Replay a season on its original engine
version from stored data and decisions.

## 4. Acceptance criteria

| ID | Rules | Criterion |
|---|---|---|
| **AC-M1-01** | R-IFC-02, R-IFC-03, R-DET-01 | Pass RFC 8785 vectors and reject NaN and infinities. Reordering genes leaves the genome hash unchanged. |
| **AC-M1-02** | R-DET-02, R-DET-03, D-58, D-63 | Fixed vectors for season seed, stream key, ChaCha20 words, bounded integers and shuffle agree on Linux and macOS. Changing one niche's stream leaves the others' children unchanged (AC-DET-02). |
| **AC-M1-03** | R-ARC-09, R-ARC-05, R-ARC-06, R-CORE-09 | Start with L-1, L-2 and L-13. Extend the layering tests each slice as the crates appear. Plant a violation for each of L-1..L-13 and see its check fail. Use fixtures for later crates. |
| **AC-M1-04** | R-CORE-14, R-CORE-18, R-SEC-09, R-M1-01 | Send tuned numbers once. Single and batched cases give identical bytes in order. Check the empty environment, fixed directory and re-canonicalized replies. A mismatch, malformed reply, wrong count or timeout raises `InfraError` naming the case. |
| **AC-M1-05** | R-CORE-19, R-STO-07, R-M1-02 | Changing a listed file, language, language version or SDK version changes SimId and each `result_key`. Reuse body outputs, rerun simulations and score again. Changing only measure code or the summary field selection changes MeasureId and the score key while preserving SimId and case results. |
| **AC-M1-06** | R-CORE-16, R-CORE-21, R-M1-02, D-20 | `habitat check` passes the good fixture and rejects each bad fixture, naming the case. Repeat the pre-season sample and run every named measure twice in fresh processes. Refuse a difference. Check batch order, chunking and that the listed files are the files hashed. Check full, selected and empty inputs. Reject duplicate or non-string fields with SP0075 and name a missing field and case. |
| **AC-M1-07** | R-CORE-13, R-CORE-15, R-STO-06 | List `sporo0.sim`, `sporo0.streams` and `sporo0.locm` in SimId. Match `sporo0` on winner and turns. Preserve imported splits, seeds and pinned hashes. Produce one unit record per deck. |
| **AC-M1-08** | R-DET-06, R-DET-07, R-DET-08, R-IFC-04, R-SEC-02 | Hash sandbox settings into `run_key`. Refuse an extra import. Fuel, guest memory and trap errors fail a gate. Host memory failure is infrastructure failure. Retry an epoch stop at most three times and never score it. No command starts the epoch timer yet (D-100). |
| **AC-M1-09** | R-SEC-03, R-SCL-06, D-59 | Reuse in-memory compilations only for matching Wasmtime and CPU settings. Plant a compiled cache file on disk and prove the sandbox never reads or deserializes it. |
| **AC-M1-10** | R-ARC-02, R-ARC-04, R-ORG-01, R-IFC-01, D-22, D-39 | `template test` passes for the number-tuning template under 50 lines with integer and choice genes. All children share one compile. Candidates cannot write the host trace. CI rebuilds with pinned tools and compares bytes outside the symbol names (D-86) and hash. Pin Wasmtime exactly. |
| **AC-M1-11** | R-LANG-02, R-LANG-04, R-LANG-06, R-LANG-07, R-M1-01 | Compile unchanged `examples/cardgame.toml` with niches and run `examples/cardgame_wide.toml`, the same setup with 25 seasons (D-76) and 14 280 matches per season (D-87). Show the plan. A bad key gives a line and stable code. `explain` covers every code. Equal meanings hash alike. Changing manifest bytes changes the hash. |
| **AC-M1-12** | R-STO-01, R-STO-02, R-STO-03, R-SCL-01, R-SCL-02, R-CORE-10 | Pass store and queue conformance suites. Only status fields change. Inject crashes to prove blob before row. First write wins, duplicate jobs reuse results and stale attempts cannot finish. Repeat overlapping batches. Reject conflicts within and across batches atomically. Only the case index adds rows per case. |
| **AC-M1-13** | R-STO-04, R-STO-05, R-SEC-08 | Mark and sweep keeps reachable blobs and waits out the grace period before deleting unreachable ones. Replay refuses expired data and names the reason. Race collection against publication. Collect either overlapping batch and keep shared keys until the last copy goes. A score restored from other runs or batches keeps those alive. Sweep expired promotion rows from the vault and keep every test output (D-79). |
| **AC-M1-14** | R-SEA-06, R-CORE-17, R-LANG-08, R-M1-02, R-M1-04, INV-3 | Test registered checks and measure thresholds. Ranking a non-`Survivor` fails to compile. Normalize before weighting. Baseline `n = 1`, score 0. Zero baseline requires `scale`. Ties prefer fewer changed items, then smaller hash. |
| **AC-M1-15** | R-SEA-09, R-STO-08, R-M1-03, D-35 | Refuse undersized strata or totals at plan check. A known improvement passes. Baseline against itself and gains below the minimum fail. At most 68 of 1 000 fixed-seed null trials pass with an in-memory `MeasureSet`. Record every test. Allow a repeat only under the same test key. Recompute the verdict from the vault matrix without owner calls and refuse a changed vault file. A crash or timeout after the claim keeps the set claimed. The same key then completes with the bytes of a clean run, unless a claimed input has expired. The sizes of the next set never stop a claimed run. |
| **AC-M1-16** | R-SEA-03, R-SEA-07, R-ORG-04, R-ORG-05, R-ORG-06, R-ORG-07, R-ORG-08, R-ORG-11, R-M1-04, D-19 | Check parent order, fresh slots, step range and clamping against fixed draws. Breed and archive use only supplied streams. Niches keep independent archives. Save organ state as a hashed blob. |
| **AC-M1-17** | R-SEA-01, R-SEA-04, R-SEA-05, R-SCL-04 | Kill at each step and resume to byte-identical results. Only one competing compare-and-set succeeds. One job takes one child through A and B. Each survivor sees all train inputs. Niches filter units by tag. Repeat with serial execution and 1, 2 and 8 threads, including reordered completions. Test abandonment at handoff, refusals, repeat and cleanup. Resume across batch publication and play only missing cases after input changes. Verify the five-hash run set. |
| **AC-M1-18** | R-CORE-20, R-DET-04, R-SEA-10 | In fast mode recheck a seeded sample every season. A simulator that diverges in season k stops the run, names the case and writes a decision. Check D-75 sample sizes, cache hits, case key on divergence and repeatability independent of batching. Restart must refuse the same case before simulation. |
| **AC-M1-19** | R-SEC-04, R-SEC-06, R-SEC-09, R-M1-05, INV-2 | Only the spawned judge runner can construct `PromotionCap`. Search access to promotion inputs fails to compile. Search facts, blobs, decisions and output match with or without promotion data. The simulator never learns the split, also not from the order of its messages. Check separate working directories. No path opens the vault as a shared blob folder. A canary in promotion inputs never leaves the vault, on a verdict or an error. |
| **AC-M1-20** | R-IFC-07, R-IFC-09, R-REL-10, R-M1-07 | Round-trip the fossil and bundle unchanged with all identities, guarantee, hash, pins and versions. Distinguish MVP 0 fossils and refuse unknown versions by name. Refuse an edited byte and an edited score. Cover an integer of 2^53 or more and another Wasmtime pin. Check a bundle without a store and compare the regrown output (D-80 to D-82). |
| **AC-M1-21** | R-QA-06, R-DET-12, R-DET-14 | Replay a stored season to the same winners with no rebuild, no simulator call and no measure call. Refuse another engine version (D-83). |
| **AC-M1-22** | R-ARC-07, R-ARC-08, R-SEA-12 | On fixtures, `why` traces the deciding genes and rules, `diff` shows changed answers, the five biggest changes, measures and cost, and `debug` shows a named backtrace and fuel profile. For promotion show only category and count (D-84). |
| **AC-M1-23** | R-SCL-04, D-40 | Measure sandbox start, simulator batch round trip and cases per second. Commit constants without host or path and derive job and worker defaults from them. |
| **AC-M1-24** | R-SEA-09, R-M1-03, R-QA-08 | The full card run beats published values on fresh promotion data, with the long setup of D-89, the train set of D-87 and the promotion set of D-91. With one and four workers the fossil, elites, scores and organ state are byte-identical. Record a failure as a “no” with no fossil. |
| **AC-M1-25** | R-CORE-13, R-CORE-14, R-CORE-15, R-CORE-16, R-CORE-17, R-M1-06, D-18 | The economy beats its frozen baseline using only the contract and SDK. Report raw baseline measures, the frozen heuristic and the equal-budget random comparison. A CI check finds no name that a habitat or the template's tables declare in any engine source outside tests, and fails on a planted one (FF-12, D-95). The template's gene names come in an earlier commit of their own (D-88). |
| **AC-M1-26** | R-LANG-07, D-38 | Under its own RFC, language Level 1 gives the same plan hash as TOML for both examples. This is outside the exit criteria. |
| **AC-M1-27** | R-REL-10 | `CHANGELOG.md` follows Keep a Changelog. The release and its fossil both give SemVer 0.1.0. |
| **AC-M1-28** | R-QA-07, R-QA-08 | Every CI runner repeats the same short seeded golden run. Compare the fossil, elites, scores and organ state byte for byte with the same fixture on every platform (FF-4). Pin one exact Python version, since SimId includes it (D-66). |
| **AC-M1-29** | R-STO-06, R-CORE-15, R-M1-03, INV-2 | Import seeded JSONL twice without duplication. Refuse a split change and any case or unit shared across splits, including a shared unit in different cases. |
| **AC-M1-30** | R-STO-08, R-M1-03, R-M0-17, D-60 | Import the MVP 0 log and refuse its spent sets for new tests. Verify the fresh LOCM set has a new hash. Refuse a spent set before the search starts. Refuse additional seasons after either verdict. The next run needs fresh inputs and only those form its set. Import refuses new rows of a tested set or with a claimed unit. The set and its counts skip stored ones. |
| **AC-M1-31** | R-DET-06, R-M1-05, D-61 | A transient timeout leaves the winner unchanged. After at most three retries a persistent timeout stops the run and names the case. Neither removes nor scores a candidate. Compare stored facts with a clean run. Repeated failures after restart log distinct attempts. Resume succeeds. |
| **AC-M1-32** | R-IFC-02, R-M1-01 | Round-trip seeds and large integers as strings across Rust and Python, including adjacent values above 2⁵³. Test correctly rounded float parsing at rounding boundaries. |
| **AC-M1-33** | R-CORE-17, R-SEA-06, INV-3 | A measure returning NaN or either infinity fails a gate. The candidate gets no score, retry or archive offer. |
| **AC-M1-34** | R-CORE-08, R-M1-05 | Trace the baseline genome and a child through the same template, clock, sandbox settings, simulator, gates and judge. Equal genomes give equal results. Use the same worker path for both. Check equal card unit records and scores with and without input selection. |
| **AC-M1-35** | R-ARC-01, R-CORE-10, INV-8 | A recording store verifies that engine reads and writes use only hashes. Refuse a reference by mutable name or path. |
| **AC-M1-36** | R-IFC-09, R-CORE-18 | Round-trip the versioned plan, simulator and template manifests, organ state and store layout and check the protocol handshake version. For each format name and refuse an unknown version. Layout 2 refuses layout 1 before querying its tables. |
| **AC-M1-37** | R-ARC-01, R-M1-05, INV-4 | Audit `sporo run` on pass and fail. Only the store and a proposed fossil may be written. The app stays untouched and no approval or commit is made. Hash every file including HEAD and index on success, baseline gate failure and divergence. Only `.sporo/` changes during search. Crash at each fossil step and repeat. A file with other bytes under the fossil's name stays untouched (D-82). |
| **AC-M1-38** | R-M1-06, R-RDM-05 | Check that the game's licence file is present, its commit is recorded and the published-number table matches its hash (D-88). Check that the pilot passed. Verify one commit pins all six design inputs by hash before any economy search. Check cohort strata and sample size. |

## 5. The MVP 1 form of the general rules

- **R-SEC-08.** Redact saved data, keep `expires_at` and run mark and sweep. Encryption at rest comes later.
- **R-SEA-05.** Stage A uses five smoke inputs. Stage B runs all train inputs for every candidate still in play.
  Niches select units by tag after summarization (D-56). Stage C waits for MVP 2.
- **R-IFC-01.** One fixed WIT world serves number tuning. No per-habitat WIT generation is needed.
- **R-SEA-07.** Persist the niche archives as the sole organ state blob in format 1 (D-73).
- **R-SEA-09.** Test against the baseline only (R-M1-03).
- **R-SEC-04 and R-SCL-06.** The private judge runs in a separate process already in MVP 1. Workers are threads.
  Cache compiled machine code in memory only (D-59).
- **R-QA-07.** Keep all MVP 0 jobs. On each pull request and push to `main`, run `cargo fmt --check`,
  `cargo clippy` and `cargo test` on Ubuntu 24.04 x86_64 and arm64 and on macOS arm64. Test the Python SDK on Python
  3.12 and 3.13 on both platforms. Rebuild the template with the pinned toolchain and compare it with the committed WASM.
  Check the short golden run on every runner. Extend the local verification script with the engine and SDK checks.
