# 11 — Organs

**Covers:** the twelve organs, what each does, its setup lines, the plug points it uses and the MVP that builds it.
**Read when:** adding, changing or configuring an organ, or checking whether one is allowed yet.
**Owns:** `R-ORG-*`.

---

## 1. The twelve organs

Each nature idea is one organ of a Sporo program. A setup file uses only the organs its problem needs (`concept/12`
§2). An organ is never built before its MVP (P-2).

| Idea | Sporo word | Part of life | Plug points (`engine/20` §3) | Built in |
|---|---|---|---|---|
| Embryo code | `seed`, `grow` | Birth | body library, variation | MVP 1 |
| Natural selection | `thrive`, `population` | Choosing | policy (the judge's score plan) | MVP 0 (Python), MVP 1 |
| Reproduction | `breed` | Making children | variation | MVP 0 (Python), MVP 1 |
| Ecosystem | `niches` | Choosing | policy, runtime hook | MVP 0 (pyribs), MVP 1 (archive, D-19), Later (hook, D-27) |
| Complaint code | `pain` | Feeling | gate | MVP 2 |
| Cooling metal | `temperature` | Choosing | policy | MVP 3 |
| Dreaming code | `sleep` | Sleeping | variation, gate | MVP 3 |
| Market | `energy`, `bid` | Living | policy | Later |
| Living code | `metabolism`, `protect` | Living | outcome feed, variation, policy | Later |
| Ant colony | `trail` | Living | outcome feed, senses | Later |
| Physics code | `field` | Living | body library | Later |
| Gossip code | `herd` | Living | runtime hook, senses | Later |
| Immune system | `immune` | Feeling | runtime hook, senses, gate | Later |

The setup lines below are sketches, not lines that the language of MVP 1 accepts; MVP 0 and MVP 1 also write the same
keys as TOML (`concept/12` §3).
Some sketches use the delivery stretch test because it shows the organ best; setup files for games, the first
audience, are in `concept/13` §2 to §5. Sections 9 and 10 are Later: read them only when one of those organs is
planned.

## 2. Birth: `seed` and `grow`

A few genes grow the whole program. Change one gene and the shape of the program changes.

```
seed Shop
  gene pages from [2, 3, 4]
  gene style from [calm, bright]
  grow app -> [menu, cart]
  grow menu when pages > 2 -> [menu, search]
  grow at most 5 steps
```

**R-ORG-01** `MVP1` `grow` is the only way from genes to a body (R-CORE-02). It has two roads (`engine/20` §2): the
parameter road reads genes as data, and the code road compiles a code gene into a helper slot.

## 3. Choosing: `thrive` and `population`

The owner says what "better" means. Sporo makes many programs and keeps the best ones each season.

```
thrive
  must deliver all orders          # a gate: fail it and you are out
  less late_orders weight 10
  less minutes_driven
  less size                        # breaks ties, stops bloat
  population 20
  budget 2 cpu-hours per night
  beat baseline or_tools           # must win against an ordinary solver
```

**R-ORG-02** `MVP0` A `must` line is a gate (INV-3): a named check with parameters, never a sentence the engine has to
guess at (`concept/12` R-LANG-08). `less` and `more` lines are scored, each divided by the baseline's value before its
weight is applied; a `less` line gains when its number falls and a `more` line when it rises, and a line whose baseline
value is zero carries a `scale` (`engine/23` R-SEA-06, D-32).

**R-ORG-03** `MVP0` `beat baseline` means two things: scores are normalized by the baseline, and a fossil is proposed
only if a paired test on the promotion set shows it beats both the live fossil and the baseline (D-5, `engine/23`
R-SEA-09).

## 4. Making children: `breed`

Each season the winners make the next season's programs, so good ideas from two programs come together.

```
breed
  parents top 20% per niche
  mix genes from 2 parents
  mix code genes with AI, 30% of children at most
  mutate 5% of genes, more when hot
  keep sleep lessons            # or: forget sleep lessons
  record family tree
```

**R-ORG-04** `MVP0` **Parents** come only from the best, for example the top 20% of each niche. Every niche keeps its
own family line.

**R-ORG-05** `MVP0` **Mixing:** a child takes some genes from each parent; then `grow` builds its body.

**R-ORG-06** `MVP0` **Mutation:** a few genes change a little at random, more when the season is hot and less when it is
cold (`temperature`, MVP 3).

**R-ORG-07** `MVP0` **Same result every time:** every random choice comes from the season's seed streams
(`engine/24` R-DET-02), so the same season makes the same children again.

**R-ORG-08** `MVP0` **Family tree:** every child records its parents. A fossil needs this tree to explain where it came
from (P-6).

**R-ORG-09** `MVP2` **AI mixing for code genes:** the AI reads both parents' code and writes a child that joins their
best parts; the child must still pass every gate. Its result is stored in the child's genes and never runs again. The
AI share is a share of children (default 30%) plus a hard monthly money cap, and a season never waits for the AI
(D-7, `engine/27`).

**R-ORG-10** `MVP3` **Sleep lessons** may pass to children (Lamarckian inheritance); the owner can switch this off.

Two risks: if the same few parents win every time, all children look alike and new ideas die; parents per niche and a
small mutation rate help. And AI mixing costs AI calls, so it has its own limit.

## 5. Choosing: `niches`

Sporo keeps the best program for each group, not one winner for all, so it always has different good answers ready.

```
niches by play_style      # fast, slow, combo; or: by archetype, by player_type, by district
```

**R-ORG-11** `MVP0` Each niche keeps its own archive of the best few (a pyribs archive in MVP 0) and its own parents.

**R-ORG-12** `Later` At runtime, the niches organ sends each live call to its niche's fossil (runtime hook). Moved from MVP 3 by D-27: it needs the runtime.

## 6. Choosing: `temperature`

When it is hot, changes are big and wild. When it cools, changes become small and careful.

```
temperature hot -> cold over 50 seasons, per niche
reheat after 10 seasons with no gain
```

**R-ORG-13** `MVP3` Temperature is per niche and computed with pinned pure math (`engine/24` R-DET-10).

## 7. Feeling: `pain`

The owner never writes the goal in full: they say what is wrong. Sporo turns each pain into a real test (a saved input
and a rule to check) and the owner confirms it.

```
pain "Order 17 was late. The driver went to the same street two times."
```

**R-ORG-14** `MVP2` A pain test is checked on all saved inputs, not only the one it came from, so a special case for
one input does not pass.

**R-ORG-15** `MVP2` Before the owner confirms a pain, Sporo shows its effect: how many saved outputs it would flip and
any clash with a `must` line or `protect`. Each pain has an author, each author a quota, and each pain an end date; the
owner can retire a pain (D-12).

**R-ORG-16** `MVP2` A pain's check is written in a tiny expression language; no code runs inside a check.

## 8. Sleeping: `sleep`

At night Sporo replays all saved inputs and pain tests, and tries simpler versions.

```
sleep at 02:00
  replay all saved days and all pain tests
  try simpler versions
  keep one only if every answer is the same
  then propose it to the owner
```

**R-ORG-17** `MVP3` A simpler version is a normal new child: it passes every gate again, then the promotion test, shadow
and the owner's yes (D-6). "Same answer" is checked on the engine's canonical outputs, not on the bytes the candidate
wrote (`engine/24` R-DET-09).

## 9. Living organs (Later)

**`energy` and `bid` (market).** Each season has a budget. Every niche gets an equal share, so new ideas are not
starved. Inside a niche, better programs win more CPU and memory.

```
energy 1000 per season
share energy equally between niches
bid cpu with rank inside the niche
```

**`metabolism` (living code).** Code must "eat" real use. Code nobody calls grows weak and is put away in the fossil
bed. Nothing is deleted, so it can come back for a quiet holiday season. Checks and safety guards never go hungry.

```
metabolism
  food = real calls
  weak after 14 seasons hungry
  move to fossil bed after 30 seasons hungry, with owner yes
  never for checks and guards
  protect yearly_report     # rare but important
```

**R-ORG-18** `Later` Putting code away needs the owner's yes, and `protect` lists what metabolism may never touch.

**`trail` (ant colony).** Good paths leave a mark. Strong marks pull more programs to them. Old marks fade.

```
trail street
  mark +1 when trip is fast
  fade 10% per season
  gene follow_trails from 10% to 90%   # always some exploring
  score candidates on a frozen copy of the trails
```

**R-ORG-19** `Later` Candidates are scored on a frozen copy of the trails, which is part of the season's senses
snapshot.

**`field` (physics code).** Data are particles and rules are forces. The answer is where things stop moving.

```
field batches
  particle order
  pull orders that are near (strength 2)
  pull orders ready at the same time (strength 1)
  push orders more than 3 km apart (strength 3)
  settle -> groups
```

**`herd` (gossip code).** Copies on many devices share rumors. A rumor becomes true when enough copies agree.

```
herd across driver_phones     # optional: a small shop can use one server
  share rumor "street blocked"
  believe when 2 of 3 agree, one vote per person
  keys live in the phone's secure chip
  a rumor changes route weights by 20% at most
  rumors never become tests or scores
  forget after 2 hours
```

**R-ORG-20** `Later` Only devices the owner enrolled may send rumors. Votes count one per person, not per device.
Rumors are signed, protected against replay, and all rumors together have one cap (D-11, `engine/25`). Rumors reach
the engine through the outcome feed and enter the senses at the next season's cut-off.

## 10. Feeling: `immune` (Later)

Sporo learns what normal input looks like. Strange input is put aside and checked. A broken part grows again from its
seed.

```
immune
  learn normal from last 14 seasons
  on strange input -> quarantine, ask owner
  quarantine costs like 3 late orders   # no hiding hard orders
  batch owner questions, 5 per day at most
  on crash -> regrow from seed
```

**R-ORG-21** `Later` Quarantine has a cost in the score, so a candidate cannot hide hard inputs by calling them strange.

## 11. Keeping a winner: `fossil`

A fossil freezes the best program with everything it needs to run the same way again: its body, its source, the
compiler version, the seed and a snapshot of its senses.

```
fossil best_route every morning at 06:00
  shadow 3 days next to the live fossil
  go live on owner yes

sporo why order 17 driver 2     # which gene, force, trail or rumor decided it
sporo diff fossil_a fossil_b    # what changed in behaviour, on saved inputs
sporo rollback                  # back to the last fossil
```

**R-ORG-22** `MVP0` A fossil is one small text file in git; big parts sit in the blob store, named by hash (`engine/22`
§4, `mvp0/30` R-M0-08 for the MVP 0 form).

**R-ORG-23** `Later` The owner's yes is a signed approval file; a rollback is a new approval that points to the old
fossil (D-3, `engine/22` §5). `sporo diff` shows behaviour, not genes (`engine/23` §4).
