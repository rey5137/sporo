# 23 — One Season

**Covers:** the eight steps of a season, staged testing, scoring against the baseline, the promotion test, shadow, the
owner's yes, and fast and live mode.
**Read when:** working on the scheduler, the judge, scoring, or the promotion test.
**Owns:** `R-SEA-*`. The MVP 0 form of each step is in `mvp0/30`.

---

## 1. The season as a state machine

**R-SEA-01** `MVP1` Progress is separate from the immutable season row (D-74). Any process may move it one step forward with
compare-and-set, so there is no leader to lose. Each step becomes jobs with hash keys; after a crash a step runs again
and finds its finished jobs by key (`engine/26`). Plan the next season before closing this one.
Closed has no successor. Only explicit abandonment can move every open season of a run to Abandoned,
which also has no successor. Refuse further advances and planning for that run (D-75).

## 2. The eight steps

**R-SEA-02** `MVP0` **Start.** `season_seed = hash(project_seed, season_no)` (`engine/24` R-DET-02). The scheduler
freezes the input set, loads each organ's saved state, and asks each senses organ for its part. Rumors and outcomes
that arrived before the cut-off go into the senses snapshot, which gets its own hash.
In MVP 1 freeze the train set and empty senses at planning. Start runs the baseline job before birth (D-74).

**R-SEA-03** `MVP0` **Birth.** For each niche, the breeder picks parents from that niche's best list. Most children
come from gene mixing and mutation, with no AI. A few fresh children come straight from the seed, to keep variety.
Record parent candidate ids, using the niche’s founding child for a fresh child (D-74).
From MVP 2, AI children are asynchronous: a request sent in one season joins the first season after its answer
arrives, and that joined season is recorded so replay still works (`engine/27`).

**R-SEA-04** `MVP1` **Grow.** Each child genome goes to grow. A body already in the cache is reused; otherwise a build
job runs. Parameter growth uses the no-input key and records fuel, trace and output or gate reason (D-74).
A failed build is saved with its log, and that child is out.

**R-SEA-05** `MVP1` **Test in stages.** One job takes one child through all stages on one worker. Stage A runs owner
checks first, then up to five train cases in case id order. Stage B completes the train set, reusing all known
results. Only then apply thresholds (D-67). A case
names its units. Niches select the resulting unit records by tag for scoring (D-56). From MVP 2, stage C runs every
confirmed pain test on all saved inputs. A failed gate stops the job.

**R-SEA-06** `MVP0` **Score and keep.** Gates first (INV-3). The judge turns the survivors' outputs into the `thrive`
numbers; each line is divided by the baseline's value before its weight is applied, so minutes and orders add up
fairly. With `n = value / baseline value`, a `less` line gains `1 - n` and a `more` line gains `n - 1`, and the score
is `sum(weight * gain) / sum(weight)`: the baseline scores 0 and higher is better. A line whose baseline value is zero
carries a `scale`, and `n = 1 + value / scale` (D-32, `concept/12` R-LANG-09). Each niche keeps its top K. Ties go to
the smaller candidate, then to the smaller hash.
In MVP 1, a negative baseline makes a score line undefined overall or in any niche where it occurs (D-72).
Record the judge’s measure calls, including gate failures. Rebuild survivors by replay through the judge (D-74).

**R-SEA-07** `MVP1` **Organs look back.** Update niche archives from the results and save them as one blob
(D-73, `engine/20` R-ARC-06). Observe in niche and child order. Publish ranks from zero and
retire prior elites idempotently. Use the new state next season only (D-74). The same rule applies to `trail`,
`temperature`, `metabolism` and `energy` when they arrive.

**R-SEA-08** `MVP3` **Sleep (night only).** Replay saved inputs and pain tests with the best of each niche, and propose
simpler children (drop a rule, shorten a list, ask the AI to shorten a code gene). A simpler child is a normal new
child (D-6, R-ORG-17).

**R-SEA-09** `MVP0` **Fossil proposal (on its schedule): the promotion test.** The judge runs the niche's best on the
promotion set with its private runner. It compares the candidate input by input with the live fossil and with the
baseline, using a paired bootstrap of the whole score over the paired units, with a set confidence and a minimum
gain (D-35). If both pass, the candidate becomes a proposed fossil (D-4, D-5). Only one proposal per niche may be in
shadow at a time. Every test of a promotion set is counted (`engine/21` R-STO-08). In MVP 0 there is no live fossil, so
the comparison is with the baseline only; the test runs once, after the last season, on one candidate for the run, and
a promotion set is tested once (`mvp0/30` R-M0-07, R-M0-11, R-M0-17). MVP 0's numbers are 95% confidence, one-sided,
10 000 resamples, a minimum gain of 0.05 and 60 promotion decks.

## 3. Two speeds

**R-SEA-10** `MVP0` **Fast mode:** seasons run back-to-back on saved data in minutes, for building and testing. **Live
mode** (`Later`): one season per night.
MVP 1 fast mode checks the baseline before season zero and rechecks each season before scoring (D-75).

## 4. Shadow and the owner's yes (Later)

**R-SEA-11** `Later` **Shadow** runs inside the engine's workers, never inside the owner's app (D-2). The runtime sends
a sample of real requests, already redacted, to the engine after it has answered them, so live answers do not slow
down. The engine runs the proposed fossil on these copies.

**R-SEA-12** `MVP1` **`sporo diff` shows behaviour, not genes:** how many answers changed, the 5 biggest changes, each
`thrive` line next to live and baseline, pains that newly pass or fail, and the cost. (MVP 0's `diff` compares win
rates and scores, `mvp0/30` R-M0-09.) Until MVP 2 the left side is the baseline or another candidate, and there are
no pains. → D-84

**R-SEA-13** `Later` **The owner's yes** comes after shadow. The owner approves on the command line or with a phone
card, and the approval is signed with the owner's key (`engine/22` R-IFC-08).
