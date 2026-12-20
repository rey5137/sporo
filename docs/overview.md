# Sporo overview

Sporo is a framework where programs live. You do not write the program: you write the world it must live in, and the
engine grows, tests and keeps the best programs, season after season. Only a frozen, signed winner (a fossil) that the
owner approved ever works with real users.

Sporo is mainly a framework with a small setup language on top, in the way Terraform is: the engine does the hard
work, and you describe what you want in short files. MVP 0 uses TOML for the setup file; the language comes from MVP 1.

## Words

| Word | Meaning |
| --- | --- |
| Candidate | One program in the contest: genes (a list of values) and a body. |
| Gene | One value the search may change, with its range. |
| Body | The program built from the genes. It has one shape: `plan(input, senses) -> output`. In MVP 0 it is a Python function; from MVP 1 it is a WASM module. |
| Senses | Everything a candidate learns from the world. A candidate can read nothing else, which is why a fossil replays the same way. |
| Season | One test round over a fixed set of saved inputs. Every time in Sporo is counted in seasons. |
| Niche | A kind of good answer (a play style, a customer group). The search keeps the best of each niche, not one overall winner. |
| Gate | A check a candidate must pass before it is ranked. |
| Fossil | A frozen winner: its genes, scores, seed and parents, so it runs and replays the same way every time. |
| Setup file | What the owner writes: `habitat`, `seed`, `thrive`, and optional organs. |

## Core rules

- **Genes make the body.** The only way from seed to body is `grow`.
- **One clock.** A season is one test round over a fixed set of saved inputs.
- **Only the fossil acts.** All other candidates run in shadow, on saved inputs and a named simulator.
- **Gates first, score second.** A candidate must pass every gate (sandbox limits, checks, complaint tests) before
  the survivors are ranked by the `thrive` lines. Before it becomes a fossil it must also pass the promotion test: a
  statistical comparison with the baseline on inputs the search never saw.
- **No change without a yes.** A new fossil goes live only when the owner says yes; the old one stays ready for
  rollback.
- **Everything is seeded.** Every random choice comes from a stream made from the project seed, so the same seed gives
  the same fossil.

## The life of a program

```
You write:   Seed (the DNA)   Habitat (data and limits)   Pressure (goals and complaints)
Loop:        [Grow] -> [Live] -> [Feel] -> [Compete] -> [Sleep] -> next season
                                                 |
                                      after the owner says yes
                                                 v
                                   [Fossil: a frozen winner you can trust]
```

Each part of the loop is an "organ" (`thrive`, `breed`, `niches`, `pain`, `sleep` and others). A setup file uses only
the organs its problem needs, and each organ arrives in its own MVP ([plan](plan/mvp-plan.md)).

## Where Sporo fits

Sporo fits where there is no strong ordinary solver: the goal is fuzzy (fun, profit), the world keeps changing, or
many good answers are needed. Each use still names an ordinary way it must beat. The first test is card-game balance,
where the baseline is hand-tuned card numbers.
