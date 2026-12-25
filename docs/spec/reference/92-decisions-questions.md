# 92 — Decisions, Open Questions and Risks

**Covers:** why each non-obvious design choice was made (`D-n`), the questions that were open and the decision that
settled each (`Q-n`), what two design reviews found, and the risks Sporo carries.
**Read when:** you are about to change a decision, or you want the reasoning a rule does not carry.
**Owns:** `D-n`, `Q-n`. Rules live in their owning files. A new decision gets the next free number and the rules it
changes point back to it.

---

## 1. Decisions

D-1 to D-15 settle where the first idea and the reviewed design disagreed; the design wins. D-30 to D-36 settle the
questions that blocked MVP 0. D-37 to D-47 settle the rest. D-48 fixes the MVP 0 battle rules and draw order.

The decisions are in three files. `grep -rn '\*\*D-56 ' docs/spec/reference` finds one by its id. A new decision goes at
the end of the last file.

| Ids | File | About |
|---|---|---|
| D-1 to D-55 | [`92a-decisions-001-055.md`](92a-decisions-001-055.md) | MVP 0 and the first design |
| D-56 to D-79 | [`92b-decisions-056-079.md`](92b-decisions-056-079.md) | the MVP 1 engine, up to the judge runner |
| D-80 on | [`92c-decisions-080-on.md`](92c-decisions-080-on.md) | fossils, the two games, the language and the MVP 1 gate |

## 2. Questions and how they were settled

Q-21 is open. A new question gets the next free number.

| ID | Question | Settled by |
|---|---|---|
| **Q-1** | The card game itself: its rules, bots, decks, what `plan` takes and returns, and the baseline numbers. | D-30 (LOCM 1.2, its published values), D-36 (sizes) |
| **Q-2** | What `decks_played` measures without real players, and how it stays a different measure from `distance_from_50pct_win_rate`. | D-31 |
| **Q-3** | The exact math for `grow`, `field` and `trail`. | D-37 |
| **Q-4** | The full grammar of the setup language. | D-38 |
| **Q-5** | Each new kind of problem needs a body template written once. How small can a template be? | D-39, D-17 |
| **Q-6** | Prompt injection: planted text in real data can push the AI toward bad code. | D-41 (a risk, §4) |
| **Q-7** | How to recover a lost owner key, and who may enroll devices for `herd`. | D-42 |
| **Q-8** | Data deletion rules per country; needs legal advice. | D-43 (a default; legal check before real users) |
| **Q-9** | Whether componentize-py builds are reproducible. | D-44 (a default; a test before Python candidates) |
| **Q-10** | The promotion test: the test, the confidence, the minimum gain, the set size, the paired unit, several niches and repeated runs. | D-35 |
| **Q-11** | Whether the nature word or the plain word comes first in learner mode. | D-45 |
| **Q-12** | Real sizes for jobs and workers, until measured. | D-40, D-85 (measured) |
| **Q-13** | 20 programs over a few nights is a small search. Sporo may never beat OR-Tools on routing. | D-46 |
| **Q-14** | Web domains and a legal trademark check for the name. | D-47 (a check before the first release) |
| **Q-15** | What a niche holds in MVP 0, what a pyribs archive per niche is, and whether one fossil or one per niche is proposed. | D-33 |
| **Q-16** | The scoring formula: how `less` and `more` lines combine, a baseline value of zero, and how a `must` line is checked. | D-32 |
| **Q-17** | The search's details: the first population, fresh children, "top 20%", the mutation, the season count, the seed encodings and the generator. | D-34 (MVP 0), D-58 and D-62 (engine) |
| **Q-18** | Where the simulator runs, in which languages, and whether a template is needed for number tuning. | D-17 (the number-tuning template) and D-29 (the owner's process, any language, one protocol) |
| **Q-19** | MVP 1's second test habitat. | D-18 (a game economy) |
| **Q-20** | Whether `niches` is in MVP 1. | D-19 (the archive in MVP 1) |
| **Q-21** | Whether `sporo0 run` writes a static HTML report before the dashboard (`delivery/62` Later). | open |

### 2.1 Options weighed for the MVP 0 blockers (kept for the reasoning)

These were the options. The choices are D-30 (Q-1), D-31 (Q-2) and D-35 (Q-10). For Q-1 none of the three rows was
taken as written: the third (an existing open card game) came closest, with LOCM answering its two objections, since
the card list is MIT-licensed and the battle rules are small.

**Q-1, the baseline.** The test means nothing if the baseline is weak, and the person who builds the search also
tunes the baseline.

| Option | For | Against |
|---|---|---|
| Hand-tune the numbers before the search exists, with a stated time limit, then freeze the file | honest: the tuner cannot know what the search will find | the game is new, so nobody has real skill at it |
| Start from balanced numbers and break a few cards on purpose | the true answer is known, so a win is easy to check | it tests repair of a known fault, not "beat a human" |
| Take the rules and numbers of an existing open card game | a real human baseline | licence, and far more rules than a small simulator needs |

Also weighed under Q-1: the cost of the simulator, which sets how many seasons a run can afford (D-36).

**Q-2, `decks_played`.**

| Option | For | Against |
|---|---|---|
| Count decks whose win rate is inside a band (45% to 55%) | simple | nearly the same as `distance_from_50pct_win_rate`, so one goal is counted twice |
| Model pick rates from win rates and score how evenly decks are picked | closer to "decks people play" | the pick model is made up; one more thing to tune |
| Count play styles that have at least one deck in the band | measures variety, which the distance line does not | coarse: only four values with three styles |
| Drop the line from the MVP 0 file | nothing invented | changes the setup file; the demo loses its `more` line |

**Q-10, the promotion test.**

| Option | For | Against |
|---|---|---|
| Paired sign test | few assumptions; no random choice, so nothing to seed | ignores the size of a gain, so the minimum gain needs a second rule; ties are dropped; weak on small sets |
| Paired bootstrap of the mean difference, pass if the lower bound is above the minimum gain | one rule covers confidence and gain | needs a seeded stream (R-M0-11) and a fixed resample count |

Points either choice must settle:

- **The paired unit.** Matches of one deck are not independent, and `changes_from_current_cards` is one number per
  candidate, not per input. The unit is likely a deck or a pairing, with the per-candidate line handled apart.
- **Several niches.** Testing the best of three niches gives three chances to pass by luck. Either correct the
  confidence for the number of tests, or propose one candidate per run.
- **Repeated runs.** The promotion set is fixed on disk. Running again with a new project seed until a fossil passes
  is the slow leak D-4 names. Options: fix the project seed and season count before the first run and record them;
  count every promotion test ever run against the set; or make a new promotion set per attempt.
- **The set size** follows from the minimum gain and the noise of a match, by a power estimate made before the set is
  generated.
- **A check of the test itself:** a candidate no better than the baseline passes no more often than the confidence
  allows, over many seeds (alongside AC-M0-11).
- **A "no" is a result.** MVP 0 asks whether the search can win. What is recorded and what happens next if the search
  loses is in D-35.

### 2.2 MVP 1 choices (kept for the reasoning)

These followed from D-16. The template part of Q-18 is settled by D-17, Q-19 by D-18, Q-20 by D-19, and where the
simulator runs by D-29.

**Q-18, the simulator.** Recommended: ship one body template for number tuning, so the owner of a balance problem
writes only the simulator, the measures and the setup file. Where the simulator runs needs a design review: it decides
what "replay" can promise for an owner's habitat (P-4). Settled by D-29.

**Q-19, the second habitat.**

| Option | For | Against |
|---|---|---|
| A game economy (`concept/13` §5), recommended | audience 1; a different shape from card balance (a season is simulated months, targets are not 50% win rates), so it shows the engine is not built around one game | needs a believable player model |
| A roguelike deckbuilder (`concept/13` §3) | audience 1; closest to what designers do by hand today | close to card balance, so it proves less |
| A fixed-body scheduler tuned by its numbers | a first step toward audience 2 without AI | serves audience 2 before audience 1 has a second habitat |
| Data cleaning (the earlier draft) | already sketched | no direct audience; needs `pain` and `immune` |

**Q-20, `niches` in MVP 1.** Recommended: the niche archive (the policy plug point, R-ORG-11) is in MVP 1, and only
the runtime hook that sends live calls to a niche's fossil (R-ORG-12) stays in MVP 3. Settled by D-19.

**Q-21, a run report before the dashboard.** Proposed: `sporo0 run` writes one static HTML file at the end of a
run, with no server: each niche's archive as a heatmap, the best score per season against the baseline, and win rates
per play style, all from train data only (INV-2). It would be a small slice after MVP0.7. Against: it is work outside
the MVP 0 exit, and the web dashboard (`delivery/62` Later) may replace it.

## 3. What the design reviews found

Two rounds of five critics each read the idea and then the architecture.

**Round 1, the idea.** All five said the twelve ideas did not yet share one core, and the program could change itself
with no one checking. The core rules (`concept/10`), the owner's yes and learner mode came from this round. Findings
by view: the language view found "candidate", "season" and fossil inputs undefined; the security view found that fake
complaints, fake orders or a stolen phone could rewrite live code; the working-developer view found that no one could
explain a route and that OR-Tools would win; the evolution view found score cheating, too little data and organs that
fight each other; the teaching view found overnight surprises, about 45 keywords and misleading metaphors.

**Round 2, the architecture.** About 40 problems. The two most serious: shadow ran unapproved code inside the owner's
app (D-2), and the hidden test set was used every season, so selection slowly learned it (D-4). Other findings led to
fenced finishing and write-once results (`engine/26`), pure saved organ state (R-ARC-06), mark-and-sweep cleanup
(R-STO-04), the decisions log (R-DET-04), memory min = max (R-DET-07), canonical JSON (R-DET-09), the paired test
(D-5), MVP 0 in Python (D-14), seven plug points (D-15), template manifests, a host-measured rule trace (R-ARC-04),
`sporo debug` and an owner inbox. Two suggestions were only partly taken: scaling stage 3 stays, marked Later, and the
custom language stays, but only after the engine works.

The honest result of both rounds: Sporo should win where there is no strong ordinary solver. Card-game balance and
data cleaning are the right first tests; routing is a stretch test Sporo may lose. Since D-16 the second test is under
review and settled as a game economy (D-18): data cleaning serves no first-row audience.

## 4. Risks

| Risk | Mitigation |
|---|---|
| **The simulator is not the game:** numbers balanced for bots may not be balanced for players, and a weak bot makes its play style look weak. | the baseline goes through the same simulator, so the comparison is fair even if the bots are not; the owner playtests before the yes; player complaints become `pain` tests (MVP 2); never fully solved. |
| **The simulator is the entry cost:** a designer with no headless game cannot start. | a short contract (`concept/10` §6), an example simulator in MVP 0, a ready template for number tuning (D-17), a simulator in any language with a Python SDK and `sporo habitat check` (D-29). |
| **Cheating the score:** evolved programs meet the words of the goal but not its meaning (specification gaming). | `must` gates, pain tests on all saved inputs, the promotion set, quarantine with a cost; never fully solved. |
| **Cost:** many programs over many seasons, and many AI calls. | hard CPU and money caps (`engine/27`), cheap parameter road, staged tests. |
| **Knowing why:** a grown program is hard to explain. | a family tree for every fossil, the host-recorded trace, `why` and behaviour-based `diff` (P-6). |
| **Changing itself while live:** a night rewrite could break a rare case. | no live self-change; every change through gates, promotion, shadow and a signed yes; rollback ready. |
| **Killing rare code:** metabolism could remove a yearly report or an emergency path. | `protect`, and put-away only with the owner's yes. |
| **Liars in the herd:** a hacked phone spreads fake rumors. | enrolled devices, signed rumors, one vote per person, one cap. |
| **Getting stuck:** a field settles in a fine but not best shape. | temperature and reheat. |
| **Privacy:** sleep replays real user inputs. | redaction, encryption at rest, end dates. |
| **Too many organs at once.** | a small core first (`seed`, `habitat`, `thrive`, `pain`, `fossil`), one organ per MVP step (P-2). |
| **CPU types:** the same answers on another CPU type are expected, not promised. | checked by replay (P-4). |
| **The LOCM card list's license:** the vendored list is MIT-licensed, but no statement covers the card names and texts on their own. | vendored only from an MIT-licensed copy, with its copyright notice and a citation of the paper (D-30, R-M0-14); the genes touch only numbers; if the authors object, the names and texts can be replaced by ids without changing a result. |
| **The published values were tuned for another game:** LOCM is balanced for a draft and for many kinds of player, not for three fixed-deck styles played by two bots. | the claim is kept small: a win shows the search beats the published values in this habitat, on decks it never saw, not that LOCM is badly balanced (P-4, P-7). |
| **`sporo0`'s LOCM engine may differ from the real game.** | a parity test against `gym-locm` (R-M0-15); the baseline and every candidate go through the same engine, so the comparison stays fair even where a rule differs. |
| **The parity test depends on a package Sporo does not control:** `gym-locm` may stop installing on a new Python. | it is a developer-only check on one pinned Python version, never needed at run time (D-30). |
| **Promotion decks are not independent:** they share matches, so the bootstrap may be too sure. | the test of the test over many seeds (AC-M0-20); one test per promotion set (D-35). |
| **Prompt injection:** planted text in real data can push the AI toward bad code. | redaction, made-up examples, no promotion data in prompts, the build sandbox, the owner's yes (D-41); never fully solved. |
