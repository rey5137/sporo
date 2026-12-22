# 10 — Core Model

**Covers:** what Sporo is, the three things the owner writes, what a candidate, a body, senses and a season are, the
core rules every organ runs under, the life loop of a program, and the habitat contract (what a simulator must provide).
**Read when:** you need the meaning of a core word, a change touches how candidates are made, run or chosen, or you
are writing a simulator for Sporo.
**Owns:** `R-CORE-*`.

---

## 1. The big idea

In Sporo you do not write the program. You write the world the program must live in. Everything is a living thing in
a habitat, and time passes in seasons. The owner writes only three things:

- **Seed:** a small DNA, a list of genes. The program grows from it, like a body from one cell.
- **Habitat:** the input data, the limits (time, memory, money), the simulator and the food (real use).
- **Pressure:** what is good, what is bad, and the owner's complaints.

For the first user, a game designer (`SPEC.md` §0), this reads: the seed is the numbers they may change, the habitat is
their headless game with its bots and saved decks, and the pressure is their win-rate targets (`concept/13` §1).

The engine does the rest. It grows many programs, lets them live on saved data, keeps the best, and makes them simpler
at night. When the owner needs a fixed version, they take a **fossil**: a frozen copy that runs the same way every
time.

| Part | What it is | Who writes it |
|---|---|---|
| The engine | runs the seasons, the sandbox, the judge and the fossils | Sporo |
| The setup language | short files with `habitat`, `seed`, `thrive` and the organs (`concept/12`) | the owner |
| The simulator and the measures | the owner's code that plays one saved case and returns its result (§6) | the owner |
| Candidates | the programs that compete, built as WASM from MVP 1 | Sporo's search or an AI |

The plan is to build the engine first and grow the setup language only where people need it (P-5).

## 2. Core rules

**R-CORE-01** `MVP0` **A candidate** is one program in the contest: its genes (a list of values) and its body. From
MVP 1 the body is one WASM component with a typed interface made from the habitat (`engine/22` R-IFC-01); in MVP 0 it
is a Python function `plan(input, senses) -> output`. An error result counts as a failed gate.

**R-CORE-02** `MVP0` **Genes make the body.** The only way from genes to a body is `grow`. AI-written code counts as one
more gene: its source (`concept/11` §2). In MVP 0 there is no grow step yet (`mvp0/30` R-M0-12).

**R-CORE-03** `MVP0` **Senses** are everything a candidate learns from the world: trail marks, herd rumors, the immune
system's model of normal, and the seed. A candidate cannot read anything else (INV-5). This is why a fossil runs the
same way again. In MVP 0 the senses hold only the seed (`mvp0/30` R-M0-12).

**R-CORE-04** `MVP0` **One clock.** A season is one test round over a fixed set of saved inputs. Every time in Sporo
is counted in seasons. One season may stand for an hour, a day or one batch of orders: the owner chooses.

**R-CORE-05** `MVP0` **Only the fossil acts.** Only the current fossil works with real users. Every other candidate runs
only inside the engine, on saved inputs and a named simulator (INV-4).

**R-CORE-06** `MVP0` **Gates first, score second.** A candidate must first pass every gate the current MVP has:
sandbox limits, checks, `must` lines, every pain test and the sleep check (in MVP 0, the `must` lines and an error
result). A candidate that fails a gate is out (INV-3). Only then are the
survivors ranked by the `thrive` lines. Before it can become a fossil, it must also pass the promotion test
(`engine/23` R-SEA-09).

**R-CORE-07** `Later` **No change without a yes.** A new fossil runs in shadow inside the engine, on copies of real
requests, next to the live one. It goes live only on the owner's signed yes. The old fossil stays ready for
`rollback` (`engine/23` §4).

With these rules most organs become helpers around one small core: `trail`, `herd` and `immune` feed the senses;
`pain` and `sleep` add gates; `temperature` sets how big changes are; `breed` makes the next season's candidates;
`metabolism` decides when old parts are put away.

## 3. Design rules of the engine

These hold under the core rules; each has an owning file.

**R-CORE-08** `MVP1` **One clock, one sandbox, one judge.** Every candidate, in any language, runs the same way and is
scored by the same fixed rules (`engine/25`, `engine/23`).
The baseline and children use the same worker path (D-75).

**R-CORE-09** `MVP1` **Seven plug points.** Organs plug in only at the body library, senses, gate, policy, variation,
outcome feed and runtime hook (INV-7, `engine/20` R-ARC-05).

**R-CORE-10** `MVP1` **Named by hash.** Genes, bodies, inputs, senses, runs and AI answers are found by hash, never
done twice (INV-8, `engine/21`).

**R-CORE-11** `MVP2` **AI is untrusted and saved.** AI text is only ever source code for the sandbox, stored before use;
the AI never sees raw customer data (INV-6, `engine/27`, `engine/25`).

**R-CORE-12** `Later` **Only signed, approved code runs in the owner's app.** The app checks the owner's signature
before it loads any fossil (`engine/25` R-SEC-05).

## 4. The life of a program

Each season, programs grow, live, feel, compete and sleep. The owner writes the three inputs; Sporo runs the loop.

```
You write:   Seed (the DNA)   Habitat (data and limits)   Pressure (goals and complaints)
                  |                  |                         |            |
                  v                  v                         v            v
Loop:   [Grow] -----> [Live] ---------------> [Feel] ------> [Compete] --> [Sleep]
        seed, grow    energy, trail, field,   pain, immune   thrive,       replay,
                      herd, metabolism                       niches,       simplify
                                                             temperature,
                                                             breed
          ^                                                                   |
          |___________________________ next season ___________________________|
                                                                              |
                                                           after owner says yes
                                                                              v
                                                       [Fossil: a frozen winner you can trust]
```

Seed feeds Grow. Habitat feeds Live. Pressure feeds Feel and Compete. At the end of Compete the winners breed and make
the next season's programs. The best program of a season can be frozen as a fossil, and the loop starts again. The
engine's exact steps are `engine/23`.

## 5. Where Sporo fits

Sporo fits where there is no strong ordinary solver: the goal is fuzzy (fun, profit), the world keeps changing, or
many good answers are needed (P-7). Game balance is all three: "fun" is fuzzy, each patch moves the game, and every
play style needs its own good answer. That is why game designers are the first users (P-8). Each habitat still names
an ordinary way it must beat (P-3). For small, well-known jobs, such as routing three drivers, an ordinary solver is
cheaper and easier to explain (`reference/92` §3).

## 6. The habitat contract

Sporo ships no game and no model of the owner's world. The owner brings a simulator; this section says what it must
do, so the cost is known before any work starts. MVP 0 has one built-in simulator written to the same shape
(`mvp0/30` R-M0-03, R-M0-10); an owner's own simulator plugs in from MVP 1.

**R-CORE-13** `MVP1` **The owner writes the simulator.** A habitat names one simulator. It is the owner's code and it
runs headless: no window, no player, no network. For a game it holds the rules and the bots.

**R-CORE-14** `MVP1` **One call, one case.** The simulator is called with three things: what the candidate produced
(for a balance problem, the game's numbers with the genes applied), one saved input (two decks, one run's scenario),
and that input's own seed. It returns the raw result of that case as plain data (who won, how many turns, gold at the
end).

**R-CORE-15** `MVP1` **Each saved input carries its own seed.** Every candidate and the baseline meet the same cases
with the same luck, so the baseline is scored once and a paired test compares like with like. The season seed feeds
the search only, never the simulator.

**R-CORE-16** `MVP1` **Same call, same result.** Every random choice in the simulator comes from the given seed. The
simulator reads no clock, no global generator, no salted hash and no unordered listing, and keeps no state from one
call to the next (INV-1). Before the first season the engine runs the baseline twice in fresh processes on up to 20 train cases
in precheck stream order (D-75) and refuses the habitat if any result differs, naming the case.

**R-CORE-17** `MVP1` **Measures are named numbers.** A measure is a named function from a set of results to one number
(win rate per deck, hours to reach level 10). `less` and `more` lines name measures. The judge, never the simulator or
the candidate, turns measures into scores (`engine/23` R-SEA-06). The baseline goes through the same simulator and the
same measures (P-3).

```
# The shape, not a signature (the protocol is R-CORE-18; MVP 0's is `mvp0/30` R-M0-03).
simulate(tuned, input, seed) -> result
  tuned    the game's numbers with one candidate's genes applied
  input    one saved case: two decks, or one run's scenario
  seed     the only source of luck
  result   plain data: winner, turns, gold at the end

measure win_rate_per_deck(results) -> number per deck
```

### Who writes what

| Piece | Who | Cost for a card game |
|---|---|---|
| Simulator: rules and bots, headless and seeded | the owner | the big cost; smaller if the game's rules already run without its screen |
| Saved inputs (decks, pairings, scenarios), or a generator for them | the owner; Sporo keeps train and promotion apart (INV-2) | a list of decks |
| Measures | the owner | a few lines each |
| Baseline: the current numbers | the owner | a file they already have |
| Setup file: genes and ranges, `thrive` lines, niches | the owner | about 30 lines (`concept/12` §3) |
| Body template | Sporo for number tuning (D-17); otherwise the owner, once per kind of problem (Q-5) | none, or one small file |
| Search, niches, gates, scores, the promotion test, seeds, replay, fossils, `why`, `diff` | Sporo | none |

Two honest limits. A fossil is only as good as the simulator: numbers balanced for bots may not be balanced for
players, so the owner playtests before the yes (`reference/92` §4). And a simulator that is slow makes the search
small: cost per case times cases per season times population sets how many seasons a run can afford.

Where the simulator runs and how the engine calls it (D-29):

**R-CORE-18** `MVP1` **The owner's process, one protocol.** The simulator is the owner's own program, in any language.
The engine starts it and speaks a versioned protocol over its standard input and output, in canonical JSON. The tuned
numbers go once per process in a `load` message, then seeded batches of (input, seed) cases follow; the program
returns one result per case, in order (D-64).
Batching changes nothing a case sees: each case is still one call with no state (R-CORE-14, R-CORE-16).

**R-CORE-19** `MVP1` **The simulator's identity.** The setup file's `simulate` names a manifest (D-65). The
manifest lists the simulator files and version. Hash the files, version and settings into the simulator id (SimId). The settings
include the language, its version and the SDK version reported at handshake (D-66). SimId enters every result's key
(`engine/21` R-STO-07). Changing a listed file runs the simulations again and reuses the bodies' outputs.
The optional list of input fields for summary belongs only to MeasureId (D-78).

**R-CORE-20** `MVP1` **Checked every season.** Besides the check before the first season (R-CORE-16), each season
rechecks 1% of distinct results rounded up (at least 20 or all if fewer), including reused results, before scoring.
Use the seeded sample and fresh process per output in D-75. Log the first differing case and both results.
Stop permanently and name the season and case even on restart. A fossil records the simulator id and that its results were
checked, not enforced (P-4).

**R-CORE-21** `MVP1` **What Sporo ships for it.** The protocol spec, a Python SDK and `sporo habitat check`, which runs
the contract tests of R-CORE-14..20 against any simulator. SDKs for other languages follow demand. A WASM simulator,
deterministic by construction, is a later option behind the same contract (`Later`).
