# RFC 0006 — A setting for the size of a mutation

- **Status:** accepted (2026-12-23, by the maintainer)
- **Affects:** R-M1-04, R-ORG-06, R-LANG-02; D-73, D-88 item 9; AC-M1-11, AC-M1-16; the setup file's `[breed]` table
  (one optional key)
- **Discussion:** to be opened

## Summary

`[breed]` gets one optional key, `mutate_step_pct`: how far one mutation may move a number, as a percent of its range.
Today `mutate_pct` sets both the chance that a number changes and the size of the change. A setup without the new key
works as before, with the same plan hash, draws and results.

## Motivation

D-73 draws a step from 1 to `S`, where `S` is `mutate_pct` percent of the gene's range and at least 1. One key for two
things means that a search with rare changes also has tiny ones. To change about one number in each child, a game with
38 genes needs `mutate_pct = 3`. With a range of 20, `S` is then 1. A larger step needs a `mutate_pct` of 10 or more,
and then every child changes four or more numbers.

The concrete case is the economy habitat. Its first search was stopped after 55 of 100 seasons. The best train score was
0.051 and had not risen since season 38. The table takes that best candidate and changes one of its 38 genes at a time,
down and up, on 750 train players:

| Size of the change | Better than the candidate | Best gain |
|---|---|---|
| 1 step | 1 of 76 | 0.002 |
| 3 steps | 7 of 76 | 0.018 |
| 8 steps | 19 of 76 | 0.073 |

The score charges about 0.0075 for each changed number, whatever the size of the change. One step seldom earns that, so
the search drops a change before it can grow. Better answers exist: a genome from the pilot's random draws changes two
numbers by 8 and 9 steps and scores 0.113 on the same players, where the search's best scores 0.048.

D-88 item 9 said that the economy needs no such key. That was wrong, and this RFC replaces it.

## Design

```toml
[breed]
parents_top_pct = 20
mutate_pct = 3          # the chance that a number changes
mutate_step_pct = 40    # the largest change, as a percent of the number's range
mix_from_parents = 2
```

- `mutate_step_pct` is an integer from 1 to 100. Anything else is refused as for the other keys (SP0030).
- `S = clamp(range * mutate_step_pct / 100, 1, 2^32 - 1)`, in the arithmetic of D-73. Without the key, `S` uses
  `mutate_pct` as today.
- Nothing else in D-73 changes. The chance for each gene, the forced single change, the direction, the uniform step
  from 1 to `S`, the clamp to the bounds and the order of the draws stay. Fresh and bred children use the same rule.
- **The plan.** The key is in the plan only when it is set to a value other than `mutate_pct`. So a setup that leaves it
  out and one that repeats `mutate_pct` mean the same and have the same plan hash (R-LANG-07).
- **Language Level 1** (RFC 0004) gets one more line in the `breed` part, `mutate_step_pct <n>`, with the same rule.

## Determinism and safety

No random choice is added. A step is still one draw, `1 + below(S)`, from the child's own mutation stream, and only `S`
differs. A candidate can see and do nothing new, and every number stays inside the setup's bounds.

## Compatibility

- **Setup files, plans, stores and runs** without the key: no change. The golden runs show it, since their files stay
  as they are.
- **Setup files with the key:** an older engine refuses the key by name, so it cannot misread it.
- **Plans, stores and bundles with the key:** an older engine refuses them too, since it reads the plan strictly and a
  fossil's bundle holds the plan. No release is tagged yet, so the plan and fossil formats stay 1.

## Alternatives

- **Do nothing.** A setup must choose between tiny steps and children with many changes. The economy search stalls.
- **Raise `mutate_pct`.** At 40 it gives steps up to 8 but changes about 15 of 38 numbers in each child, which costs
  about 0.11 in score before any gain.
- **Charge for the distance of a change, not for the change itself.** That changes the goals of the economy, and it
  helps only this one game. The goals stay as they are.
- **Larger steps in the genes.** With a range of 5, one step would be four times as wide, but then the search could not
  fine-tune.
- **A step in whole units instead of percent.** Genes in one setup can have ranges of 12 and of 5 000. A percent fits
  both.
- **Steps that shrink over the seasons, or adapt.** More state and more rules. A uniform draw from 1 to `S` already
  mixes small and large steps.

## Resolved questions

- **The value for the economy: 100.** Three runs of 25 seasons used 500 train players of each type. Each winner was then
  scored on the 900 tuning players, which no search has used:

  | `mutate_step_pct` | Train score | Tuning score |
  |---|---|---|
  | 20 | 0.119 | 0.114 |
  | 40 | 0.183 | 0.182 |
  | 100 | 0.231 | 0.229 |

  Each value ran once. The winner at 100 puts most of the numbers it changes at the edge of their range.

## Unresolved questions

- Whether the card game gains from the key. Its steps are also 1 today. Test it separately.
