# 12 — Setup Language

**Covers:** the setup file's five parts, how to pick organs, its TOML form, how setup files are checked, and where the
grammar of the language is.
**Read when:** reading or changing the setup file's shape, or a key that either form accepts.
**Owns:** `R-LANG-*`.

---

The **setup file** is what the owner writes. A **body template** (`engine/20` §2) is the program skeleton for one kind
of problem, which the genes steer. The two are easy to mix up.

## 1. The five parts

Every setup file has the same five parts, whatever the problem. The organs in the middle are optional.

The text below is a sketch, not the grammar: many of its lines have no key. RFC 0004
[§9](../../../rfc/0004-language-level-1.md) says what each one becomes.

```
habitat <Name>                      # 1. the world
  input <name>: <type>
  output <name>: <type>
  limit <time, memory or money>
  simulate <the owner's simulator and how much to run>
  keep saved inputs <n> seasons

seed <Name>                         # 2. the DNA
  gene <name> from [<choices>]
  grow <part> -> [<smaller parts>]

thrive                              # 3. what is better
  must <hard rule>
  less <measure> weight <n>         # or: more <measure>
  population <n>
  budget <cpu time> per night
  beat baseline <the ordinary way>

breed                               #    how winners make children
  parents top <n>% per niche
  mix genes from 2 parents
  mutate <n>% of genes, more when hot

# 4. optional organs, only if the problem needs them:
#    niches, temperature, energy, metabolism,
#    trail, field, herd, immune, pain, sleep

fossil <Name> every <time>          # 5. the trusted winner
  shadow <n> days, go live on owner yes
```

**R-LANG-01** `MVP0` Every setup file names a baseline (P-3). A setup file without one is refused.

**R-LANG-02** `MVP1` A setup file is checked against its body template's manifest (gene names, kinds, ranges, helper
slots). `MVP3` Also check the learner level (`concept/14`). Refuse an organ before its level with a short error.

## 2. Picking organs

A game-balance setup file needs `breed` and `niches`, and later `pain`; the first two questions cover it. The organs
from `field` down are Later (`concept/11` §1).

One question per organ:

- **Good programs should share their best parts?** Keep `breed`. Most problems need it, and the template has it.
- **Many different good answers needed?** Add `niches`.
- **Things placed in space (a screen, a map)?** Add `field`.
- **Paths used again and again?** Add `trail`.
- **Many copies on many machines?** Add `herd`.
- **Strange or dangerous input?** Add `immune`.
- **People who can say "this is wrong"?** Add `pain`.
- **Code that grows old and unused?** Add `metabolism` and `sleep`.

## 3. The TOML form (MVP 0 and MVP 1)

TOML is one of the two forms of the setup file; the language (§5) is the other, with the same keys (P-5, D-14). The
MVP 0 file:

```toml
[habitat]
name = "CardGame"
input = "decks"
simulate = "bot_matches"
matches_per_season = 3480  # the size of the train set; every candidate plays all of it

[seed]
name = "Cards"
genes = [
  { name = "cost",    each = "creature", min = 0, max = 12 },
  { name = "attack",  each = "creature", min = 0, max = 12 },
  { name = "defense", each = "creature", min = 1, max = 12 },
]

[thrive]
must = [{ check = "cards_changed_at_most", value = 40 }]
less = [
  { measure = "distance_from_50pct_win_rate", weight = 10 },
  { measure = "changes_from_current_cards",  weight = 1, scale = 40 },
]
more = [{ measure = "decks_played", weight = 2 }]
population = 20            # children for each niche in each season
baseline = "examples/baseline_cards.toml"

[breed]
parents_top_pct = 20
mutate_pct = 1             # a chance for each gene
mix_from_parents = 2

[niches]
by = "play_style"          # fast, slow, combo

[run]
project_seed = 42
seasons = 100
mode = "fast"              # fast = seasons back-to-back on saved data

[fossil]
every = "patch"
```

**R-LANG-03** `MVP0` Tables map one to one onto the parts of §1: `[habitat]`, `[seed]`, `[thrive]`, `[breed]`, one
table per optional organ, `[fossil]`, plus `[run]` for the project seed, the season count and the mode.

**R-LANG-04** `MVP0` The reader accepts only the tables and keys the current MVP uses. An unknown table or key is an
error, never ignored (P-2). From MVP 1 a file whose name ends in `.sporo` is in the setup language (§5) and every other
file is TOML; both forms accept the same keys, and an unknown word or line of the language is refused the same way. Also
refused are a missing key and a value of the wrong type. In MVP 0 the accepted set is exactly the file above, and the
error names the table and the key: the standard TOML reader gives no line numbers (`docs/code-conventions.md` CC-PY-03).
From MVP 1 the error names the line. `matches_per_season` is the number of matches in the train set; a file whose number
differs from the set on disk is refused (D-98). `MVP1` The key set adds a measure's `scope`, `at_least`, `at_most` and
`cases_per_season`, and relative paths such as `baseline` resolve against the project root (D-65, D-67). In `[breed]`,
the optional `mutate_step_pct` (1 to 100) is the largest change as a percent of the gene's range. Without it
`mutate_pct` sets the chance and the size (D-90).

**R-LANG-05** `MVP0` A gene is `{ name, each, min, max }`: an integer per `each` item, bounds inclusive. In MVP 0 the
only item kind is `creature`, and the gene names are `cost`, `attack` and `defense` (D-30). A baseline value outside
its gene's range is refused. Choice genes (`{ name, from = [...] }`), lists and grow rules come with the parameter road
in MVP 1. The template manifest maps each `each` kind to its table explicitly (`creature` → `creatures`).
D-71 paths match `name "." (name|index) "." name` and fit in 255 bytes. Names, including `each`, match
`[a-z][a-z0-9_]{0,63}` and indices match `0|[1-9][0-9]{0,14}`. Check the original spelling.

**R-LANG-08** `MVP0` A `must` line is a named check with its parameters, `{ check = "<name>", ... }` in TOML or `must
check <name> <param> <value>` in the language, registered like a measure. A sentence is refused: nothing in a setup file
is guessed at (D-32). MVP 0 knows one check, `cards_changed_at_most` with `value`. `MVP1` A `must` line may instead be
`{ measure, at_least | at_most }`, in the language `must measure <name> at_least <x>` or `at_most <x>` (D-67).

**R-LANG-09** `MVP0` A `less` or `more` line is `{ measure, weight }`, with an optional `scale`. `scale` is the size of
one unit of a measure whose baseline value is zero. It is required when the baseline's value is zero and refused with
an error naming the line otherwise, per scope in MVP 1 (D-32, D-67, `engine/23` R-SEA-06).
In MVP 1, a negative baseline with or without `scale` is a setup error naming the line, scope and value (D-72).

## 4. Errors

**R-LANG-06** `MVP1` Every error has a stable code shown with `sporo explain <code>`. In learner mode the message is
what went wrong, which line, and one fixed example, in 12 words or fewer (`concept/14` R-LRN-05).

**R-LANG-07** `MVP1` **One plan.** Every form of the setup file (TOML, then the language) compiles to the same checked
plan, written as canonical bytes and named by its hash (`engine/21` plans). The engine reads only the plan, never the
setup text. The same meaning gives the same plan hash whichever form it was written in, so moving a file from TOML to
the language changes no stored result (P-5).

## 5. The language

The grammar of language Level 1 is RFC 0004 [§2](../../../rfc/0004-language-level-1.md), and its §3 gives the one form
of each TOML key (D-38, D-96). No form exists without a key. A later key brings its own form, by RFC.
