# RFC 0004 — Setup language, Level 1

- **Status:** accepted (2026-12-24, by the maintainer)
- **Affects:** R-LANG-04, R-LANG-06, R-LANG-07, R-LANG-08; D-14, D-38; AC-M1-26; `concept/12` §1, §3 and §5;
  `concept/13`; the CLI commands that read a setup file. No setup-file key changes.
- **Discussion:** to be opened

## Summary

This RFC gives the setup file a second text form, next to TOML. Every TOML key that the engine accepts today gets one
form, and there is no form without a key (D-38). Both texts compile to the same plan, with the same hash (R-LANG-07).
TOML stays supported. The change is for owners who write setup files. The engine, the plan and every stored result stay
as they are.

"Level 1" here is the first level of the *language*. It is not the learner level of `concept/14`. This level covers
`breed`, `niches` and `run`, because both example files use them.

## Motivation

- **The spec promises it.** D-38 asks for a one-to-one surface of the keys in use after two habitats. MVP1.21 builds it,
  and AC-M1-26 checks it. Neither can start without an accepted grammar.
- **TOML hides the few lines that matter.** In `examples/cardgame.toml`, a gene is an inline table with four quoted or
  numeric fields. A designer edits the range, but has to read braces, commas and quotes around it.
- **The sketches are read as a grammar.** `concept/12` §1 and `concept/13` show sentences that no rule can check. A real
  grammar ends that confusion.

The gain is small. It is a form that is easier to read, not a new ability. "Do nothing" is a fair choice; see
Alternatives.

## Design

### 1. The form in one minute

The card file starts like this:

```
habitat CardGame
  input decks
  simulate bot_matches
  matches_per_season 3480
```

Four rules cover the whole language:

1. One line holds one thing. The first word says what it is.
2. Seven words open a part: `habitat`, `seed`, `thrive`, `breed`, `niches`, `run` and `fossil`. A part ends where the
   next one starts, or at the end of the file.
3. Inside a part, a key with one value is the TOML key, a space and the value: `population 20`.
4. Only `gene`, `must`, `less` and `more` have a longer shape.

Indentation has no meaning. The examples indent by two spaces so that people can see the parts.

### 2. Grammar

**Characters.**

- The file is UTF-8. One byte order mark at the start is skipped, as the TOML reader does today.
- A line ends with LF or CRLF. A last line without a line end is read as if it had one. A CR alone is an error.
- A blank is a space or a tab. Blanks may stand before the first token of a line and after the last one.
- Two tokens on one line need at least one blank between them. A comment needs none before it.
- A line cannot be continued on the next one.
- `#` starts a comment, except inside a string. The comment runs to the end of the line.
- A **hidden** character is one that a reader cannot see or that reorders the text: U+0000 to U+001F, U+007F to U+009F,
  U+202A to U+202E, and U+2066 to U+2069. It is an error everywhere, except for the blanks, line ends and tabs in
  comments named here. A string writes it as an escape.

**EBNF.** `,` joins, `|` chooses, `[ ]` is optional, `{ }` repeats zero or more times, `-` excludes, and `? ?` is prose.
In the rules down to `param`, `,` also stands for the blanks between tokens. In the token rules it joins characters
directly.

```
setup      = [ bom ] , { empty } , part , { part } ;
part       = habitat | seed | thrive | breed | niches | run | fossil ;

habitat    = "habitat" , name , end , { habitat_ln } ;
habitat_ln = ( "input" , name
             | "simulate" , name
             | "matches_per_season" , integer
             | "cases_per_season" , integer ) , end ;

seed       = "seed" , name , end , { gene } ;
gene       = "gene" , name , "of" , "each" , name , "from" , integer , "to" , integer , end ;

thrive     = "thrive" , end , { thrive_ln } ;
thrive_ln  = ( must | score | "population" , integer | "baseline" , string ) , end ;
must       = "must" , ( "none" | "check" , name , { param } | "measure" , name , bound ) ;
bound      = ( "at_least" | "at_most" ) , number ;
score      = ( "less" | "more" ) , name , { option } ;
option     = "weight" , number | "scale" , number | "scope" , name ;

breed      = "breed" , end , { breed_ln } ;
breed_ln   = ( "parents_top_pct" | "mutate_pct" | "mutate_step_pct" | "mix_from_parents" ) , integer , end ;

niches     = "niches" , "by" , name , end ;

run        = "run" , end , { run_ln } ;
run_ln     = ( "project_seed" , integer | "seasons" , integer | "mode" , name ) , end ;

fossil     = "fossil" , "every" , name , end ;

param      = name , ( number | string | "true" | "false" ) ;

end        = [ comment ] , newline , { empty } ;
empty      = [ comment ] , newline ;
comment    = "#" , { visible | tab } ;

name       = word | string ;
word       = ( letter | "_" ) , { letter | digit | "_" } ;
number     = integer | decimal ;
integer    = "0" | [ "-" ] , nonzero , { digit } ;
decimal    = [ "-" ] , ( "0" | nonzero , { digit } ) , ( fraction , [ exponent ] | exponent ) ;
fraction   = "." , digit , { digit } ;
exponent   = "e" , [ "-" ] , digit , { digit } ;
string     = '"' , { visible - ( '"' | "\" ) | escape } , '"' ;
escape     = "\" , ( '"' | "\" | "u" , hex , hex , hex , hex ) ;

letter     = ? A to Z or a to z ? ;
nonzero    = ? 1 to 9 ? ;
digit      = "0" | nonzero ;
hex        = digit | ? a to f ? ;
visible    = ? any Unicode character that is not hidden ? ;
tab        = ? U+0009 ? ;
newline    = ? LF or CRLF ? ;
bom        = ? U+FEFF ? ;
```

**Rules that EBNF does not show.**

- **Order.** Parts may come in any order, and so may the lines inside a part. TOML allows the same.
- **Once.** A part, a one-value line, an option and a parameter may each appear once. `gene`, `must`, `less` and `more`
  may repeat.
- **Required.** The table in §3 says which lines and options must be there. No default is added.
- **`must none`** writes the empty list `must = []`. It stands alone: no other `must` line may be in the file. A file
  with no `must` line at all is refused, because the TOML key is required too.
- **Names.** A name that fits `word` is written bare. Any other name is written as a string, for example `"5_unlocks"`.
  Quotes around a name that fits `word` are an error, so each name has one spelling.
- **Paths and text.** `baseline` and text parameters are always strings. A path uses `/` and resolves against the
  project root (D-65).
- **Escapes.** `\u` is only for hidden characters, and its letters are lowercase. All others are written as they are.
- **Numbers.** There is no `+`, `_`, `,`, `%`, leading zero, `inf` or `nan`. An integer must fit in 64 bits, signed or
  unsigned. A decimal must be finite.
- **No reserved words.** The place on the line decides. A gene may be named `scope`.

### 3. Every key and its form

The key set comes from `setup` and `compile` in `engine/crates/sporo-plan/src/lib.rs`, not only from the docs. "Name"
and "string" are the tokens of §2. A manifest name is one that the simulator manifest declares.

| TOML key | Language form | Type | Required | Plan field |
|---|---|---|---|---|
| `habitat.name` | `habitat <name>` | name | yes | `habitat.name` |
| `habitat.input` | `input <name>` | name | yes | `habitat.input` |
| `habitat.simulate` | `simulate <name>` | name | yes | `habitat.simulate`; also picks the manifest for `manifest_hash` |
| `habitat.matches_per_season` | `matches_per_season <n>` | integer | exactly one of these two | `habitat.cases_per_season` |
| `habitat.cases_per_season` | `cases_per_season <n>` | integer | exactly one of these two | `habitat.cases_per_season` |
| `seed.name` | `seed <name>` | name | yes | `seed.name` |
| `seed.genes` | one `gene` line for each entry | list | yes, at least one | `seed.genes` |
| `seed.genes[].name` | `gene <name>` | name | yes | `seed.genes[].name` |
| `seed.genes[].each` | `of each <name>` | name | yes | `seed.genes[].each` |
| `seed.genes[].min` | `from <n>` | integer | yes | `seed.genes[].min` |
| `seed.genes[].max` | `to <n>` | integer | yes | `seed.genes[].max` |
| `thrive.must` | one `must` line for each entry, or `must none` | list | yes, may be empty | `thrive.must` |
| `thrive.must[].check` | `must check <name>` | manifest name | this or `measure` | `thrive.must[].check` |
| `thrive.must[].<param>` | `<param> <value>` | as the manifest says | each declared parameter | `thrive.must[].<param>` |
| `thrive.must[].measure` | `must measure <name>` | manifest name | this or `check` | `thrive.must[].measure`, `kind` and `scope` |
| `thrive.must[].at_least` | `at_least <x>` | number | exactly one bound | `thrive.must[].at_least` |
| `thrive.must[].at_most` | `at_most <x>` | number | exactly one bound | `thrive.must[].at_most` |
| `thrive.less` | one `less` line for each entry | list | one line of `less` or `more` | `thrive.less` |
| `thrive.more` | one `more` line for each entry | list | one line of `less` or `more` | `thrive.more` |
| `thrive.less[].measure` | `less <name>` | manifest name | yes | `thrive.less[].measure` and `kind` |
| `thrive.less[].weight` | `weight <x>` | number | yes | `thrive.less[].weight` |
| `thrive.less[].scale` | `scale <x>` | number | no (R-LANG-09) | `thrive.less[].scale` |
| `thrive.less[].scope` | `scope <name>` | `all` or `niche` | no | `thrive.less[].scope` and `tag` |
| `thrive.more[].measure` | `more <name>` | manifest name | yes | `thrive.more[].measure` and `kind` |
| `thrive.more[].weight` | `weight <x>` | number | yes | `thrive.more[].weight` |
| `thrive.more[].scale` | `scale <x>` | number | no (R-LANG-09) | `thrive.more[].scale` |
| `thrive.more[].scope` | `scope <name>` | `all` or `niche` | no | `thrive.more[].scope` and `tag` |
| `thrive.population` | `population <n>` | integer | yes | `thrive.population` |
| `thrive.baseline` | `baseline "<path>"` | string | yes | `baseline_hash`: the file's content, not its path |
| `breed.parents_top_pct` | `parents_top_pct <n>` | integer | yes | `breed.parents_top_pct` |
| `breed.mutate_pct` | `mutate_pct <n>` | integer | yes | `breed.mutate_pct` |
| `breed.mutate_step_pct` | `mutate_step_pct <n>` | integer, 1 to 100 | no (RFC 0006) | `breed.mutate_step_pct`, only if it differs from `mutate_pct` |
| `breed.mix_from_parents` | `mix_from_parents <n>` | integer | yes | `breed.mix_from_parents` |
| `niches.by` | `niches by <name>` | manifest name | only if the part is there | `niches.by`; also picks `niches.values` |
| `run.project_seed` | `project_seed <n>` | integer, 0 to 2^64 − 1 | yes | `run.project_seed` |
| `run.seasons` | `seasons <n>` | integer | yes | `run.seasons` |
| `run.mode` | `mode <name>` | `fast` | yes | `run.mode` |
| `fossil.every` | `fossil every <name>` | `patch` | yes | `fossil.every` |

- The tables `[thrive]`, `[breed]` and `[run]` become the lines `thrive`, `breed` and `run`. The other four tables share
  their line with a key. Every part but `niches` is required.
- `must check` takes its parameters as pairs: `must check cards_changed_at_most value 40`. A decimal parameter also
  accepts an integer, as in TOML. A whole-number parameter does not accept `40.0`.
- TOML needs quotes around a project seed above the largest signed 64-bit integer. The language always writes plain
  digits.
- The manifest, `sporo-project.toml` and the baseline file keep their own formats.

### 4. Both example files

`examples/cardgame.sporo`, the same setup as `examples/cardgame.toml`:

```
habitat CardGame
  input decks
  simulate bot_matches
  matches_per_season 3480   # the size of the train set; every candidate plays all of it

seed Cards
  gene cost of each creature from 0 to 12
  gene attack of each creature from 0 to 12
  gene defense of each creature from 1 to 12

thrive
  must check cards_changed_at_most value 40
  less distance_from_50pct_win_rate weight 10
  less changes_from_current_cards weight 1 scale 40
  more decks_played weight 2
  population 20             # children for each niche in each season
  baseline "examples/baseline_cards.toml"

breed
  parents_top_pct 20
  mutate_pct 1              # a chance for each gene
  mix_from_parents 2

niches by play_style        # fast, slow, combo

run
  project_seed 42
  seasons 100
  mode fast                 # fast = seasons back-to-back on saved data

fossil every patch
```

`examples/economy.sporo`, the same setup as the frozen `examples/economy.toml` (D-88, D-92):

```
habitat Economy
  input players
  simulate economy          # -> habitats/economy.sim.toml
  cases_per_season 3000

seed Steps                  # 10 is the published number; each step is about 15%
  gene cost_step of each worker from 0 to 20
  gene rate_step of each worker from 0 to 20
  gene price_step of each research from 0 to 20
  gene reputation_step of each research from 0 to 20

thrive
  must check in_tier_order
  must measure lowest_type_share_with_5_unlocks at_least 0.9
  less longest_wait_share weight 4 scope all
  less unlocks_missed weight 2 scope all
  less changes_from_published weight 1 scale 19
  population 20
  baseline "examples/baseline_economy.toml"

breed
  parents_top_pct 20
  mutate_pct 3              # about one changed gene for each child
  mutate_step_pct 100       # a change may reach any value of the range (RFC 0006, D-92)
  mix_from_parents 2

niches by player_type       # clicker, idler, planner

run
  project_seed 7
  seasons 100
  mode fast

fossil every patch
```

D-88 and D-92 replace the economy setup of RFC 0002 §7. The grammar does not depend on the names or numbers.

### 5. Why the plan hash is the same

The language parser does not build a plan. It builds the same value tree, with the same key names, that the TOML reader
builds. It also builds the same map from each key to its line. One shared checker and one shared `compile` do the rest:

```
TOML text     -> TOML reader     --+
                                   +-> value tree + line map -> checks -> compile -> canonical plan -> plan_hash
language text -> language parser --+
```

The hash covers only the canonical plan bytes. So equal trees give equal hashes. A difference in the text cannot reach
the plan, except through the tree.

| Difference between two files | Plan hash | Why |
|---|---|---|
| TOML or the language | same | both give the same tree |
| comments, blanks, indentation, line ends | same | they never enter the tree |
| order of parts, of one-value lines, of options and of parameters | same | canonical JSON sorts object keys |
| `matches_per_season` or `cases_per_season` | same | `compile` writes both as `cases_per_season` |
| `4`, `4.0` or `4e0` as a weight, scale or bound | same | `compile` turns each into the same 64-bit float |
| `scope` left out, or written with the manifest's default | same | `compile` always writes the scope |
| `mutate_step_pct` left out, or equal to `mutate_pct` | same | `compile` leaves out the equal value (D-90) |
| another baseline path with the same bytes | same | the plan keeps only the content hash |
| **order of `gene` lines** | **different** | `seed.genes` is an array, and arrays keep their order |
| **order of `less` lines, of `more` lines or of `must` lines** | **different** | the same; judging also follows this order (D-72) |
| a `less` line moved past a `more`, `must` or `population` line | same | each list keeps only its own order |

The parser keeps the order of the file and never sorts. So the n-th `gene` line is the n-th entry of `genes`. The same
holds for `less`, `more` and `must`. To move a file from TOML without changing its hash, keep these orders.

**The economy freeze.** AC-M1-38 freezes the bytes of `examples/economy.toml`. `examples/economy.sporo` is a second file
with the same plan. It does not replace the frozen one, so it needs no new freeze.

### 6. Errors

Every error keeps today's shape on the command line: `<file>:<line>: <code> <message>`. The parser stops at the first
error. A line number is the line of the wrong token. For something missing, it is the line that should hold it: the
option's line, then the part's first line, then line 1.

**Existing codes that apply.** The checks after parsing are shared, so their codes and meanings stay:

| Codes | Case |
|---|---|
| SP0002 | an unknown first word on a line, an unknown option, or a line in the wrong part |
| SP0004, SP0006, SP0007, SP0008 | file, path, project root and UTF-8 |
| SP0011 | a well-formed value of the wrong kind, such as `population "20"` or `population 20.0` |
| SP0012 | a required part, line or option that is missing |
| SP0018, SP0022, SP0027 to SP0047 | names, ranges, genes, seed, checks, measures, weights and scopes |
| SP0050, SP0060 to SP0064, SP0066 to SP0068 | baseline, gene paths, template and set sizes |

SP0030 also covers an integer that does not fit in 64 bits. SP0047 also covers a decimal that is not finite. SP0001
stays a TOML-only code.

**New codes.** Four kinds are needed. Each takes the next free number when it is built. No existing code changes.

| Kind | Case | Why no existing code fits |
|---|---|---|
| Bad text | a hidden or unknown character, an open string, a bad escape, or a number such as `3,480`, `20%` or `007` | SP0001 tells the reader to use valid TOML |
| Bad line | a word that is missing, wrong, extra or wrongly quoted, or `must none` next to another `must` | the same |
| Repeated | a part, a one-value line, an option or a parameter given twice | TOML reports this as SP0001 |
| Wrong form | the first line with content starts with `[`, so the file is TOML | the fix is a new file name, not a new line |

**Sample messages.** Each has 12 words or fewer, as R-LANG-06 asks for learner mode:

- `Line 4: 3,480 is not a number. Write 3480.` (bad text)
- `Line 12: keep is not a must form. Example: must check in_tier_order.` (bad line)
- `Line 17: unknown word beat. Example: baseline "examples/baseline_cards.toml".` (SP0002)

**Wording.** Today's checker names a TOML path in its messages, such as `thrive.less.0.weight missing key`. For a
language file, the message must use the words on the line: `less has no weight`. The help texts of SP0001 and SP0012
should also fit both forms. Texts may change; codes may not.

**Hostile text in a message.** A message shows at most 40 characters of the file's text and writes hidden characters as
escapes. So a setup file cannot send control codes to a terminal.

### 7. How the CLI tells the two forms apart

- A file whose name ends in `.sporo` is read as the language. Every other name is read as TOML, as today. The check is
  exact, so `.SPORO` is TOML.
- The CLI resolves symlinks first, as D-65 already does. The name of the resolved file decides.
- The CLI never guesses from the content and never tries the other form after an error.
- TOML in a `.sporo` file gives the "wrong form" error: `Line 1: this is TOML. Name the file .toml.`
- Language text in a `.toml` file gives SP0001 at its first line. The help text of SP0001 adds that language files end
  in `.sporo`.
- One function in the CLI reads every setup file. So `plan check`, `plan show`, `habitat check` and `run` all accept
  both forms. No flag is added.

The engine's store is a folder named `.sporo`. It does not clash: `cardgame.sporo` is not matched by the ignore rule
`.sporo/`, and the name `.sporo` alone has no extension. The two do look alike; see Resolved question 2.

### 8. Parser and cost

**Recommendation: a handwritten parser** in a new module of `sporo-plan`, with no new dependency.

- The grammar is one line at a time, with no nesting and no operators. A tokenizer splits a line, and a `match` on the
  first word reads the rest.
- The parser counts lines as it reads, so every line number is exact.
- It gives its own message for each missing word. Short messages (R-LANG-06) need that control.
- It uses no recursion and one pass, so time and memory grow with the size of the file.
- The parser checks shapes only. It reads options and parameters as pairs and leaves unknown, missing and out-of-range
  ones to the shared checker. So each rule lives in one place.
- The expected size is about 300 lines without tests. `Setup` gains a second way in; `compile` does not change.

A parser library would add a dependency to review and pin, and its own error text to translate. `winnow` is already in
the lock file through `toml`, but it is a tool for harder grammars than this one.

### 9. Where the sketches cannot become Level 1

The sketches in `concept/12` §1 and `concept/13` are drawings of an idea. Many lines in them have no key, or hide a
measure behind a sentence. R-LANG-08 refuses sentences: nothing in a setup file is guessed at.

| Sketch | Level 1 |
|---|---|
| `must keep every price above the one before it` | not possible as a sentence. The owner registers a check, then writes `must check <name>`. |
| `must let every player type reach level 10` | the owner registers a measure, then writes `must measure <name> at_least <x>`. |
| `must change at most 40 cards` | `must check cards_changed_at_most value 40` |
| `less distance from a 50% win rate, for every deck` | `less distance_from_50pct_win_rate weight 10`. The weight is required. |
| `more decks that people play` | `more decks_played weight 2` |
| `input decks: list of Deck` | `input decks`. No key holds a type. |
| `simulate 3,480 bot matches per season` | two lines: `simulate bot_matches` and `matches_per_season 3480` |
| `simulate 3,000 players for 30 days per season` | the same, with `cases_per_season`. The 30 days belong to the simulator. |
| `gene price of each upgrade from 10 to 10,000` | the same line, with a lowercase item kind and `10000` |
| `parents top 20% per niche` | `parents_top_pct 20` |
| `mix genes from 2 parents`, `mutate 1% of genes` | `mix_from_parents 2`, `mutate_pct 1` |
| `beat baseline current_rates` | `baseline "<path>"`. No key gives a baseline a short name. |
| `fossil Cards every patch, go live on owner yes` | `fossil every patch`. No key holds a fossil name or a go-live rule. |
| `output`, `limit`, `keep saved inputs`, `budget`, `grow`, `code gene`, `shadow`, `pain`, other organs | no form. Level 1 has no key for them. |

The sketches also leave out things that Level 1 requires: the `run` part, every weight and, in the card sketch, the
baseline.

### 10. Rules that change on acceptance

- **`concept/12`:** R-LANG-04 and R-LANG-08 name both forms. §5 points to the grammar. §1 and `concept/13` say that they
  are sketches and link to §9 of this RFC.
- **`docs/architecture/04` §8.2:** the row for the setup file drops the `sporo` line (Resolved question 1).
- **`reference/92`:** one new decision records the grammar, the file extension and the new error kinds.

### 11. Test plan for AC-M1-26

**Same hash.**

- Both pairs of example files compile to equal plan bytes and equal hashes, through the library and through
  `sporo plan show`.
- For each row of the table in §3, one changed value gives the same new hash in both forms. This proves that no key is
  dropped.
- Each row of the table in §5 has a test. The rows marked "different" also check that TOML with the same new order gives
  the same new hash.
- Names outside `word`, text with escapes, large integers, the largest project seed, `must none` and a file without
  `niches` each match their TOML twin.

**One refusal for each kind of error.**

- Each new code has at least one test that checks the code and the line.
- Each shared setup code runs on a TOML file and on its language twin. Both give the same code, and each gives its own
  right line.
- Each sample message is checked word for word, with its word count.
- The existing test that every code is raised somewhere, and that `sporo explain` knows it, covers the new codes too.
- TOML text in a `.sporo` file, language text in a `.toml` file, and a symlink from one name to the other each behave as
  §7 says.

**Hostile input.** Each case ends with an error or a valid plan. None may panic, hang or print a control character:

- broken UTF-8, a NUL, a lone CR, two byte order marks, and hidden characters in a word, a string and a comment;
- an open string at the end of a line and of the file, and bad, short, uppercase or surrogate `\u` escapes;
- numbers with thousands of digits, `1e999`, `-0`, `1e`, `.5` and `--1`;
- an empty file, a file of comments only, and a line before the first part;
- one line of 10 MB, and one million `gene` lines, within a time limit;
- every prefix of both example files, cut at each byte;
- both example files with each single byte replaced by a few fixed bad bytes.

The economy pair needs the economy manifest, its baseline and the item kinds `worker` and `research` in the template. If
they are not there yet, its test uses small stand-ins and switches to the real files when they land.

## Determinism and safety

- **No random choice is added.** The parser is a pure function of the file's bytes. It reads no clock, locale or
  environment.
- **The engine never sees the text** (R-LANG-07). It gets the plan, so seasons, fossils and replay cannot tell which
  form was used.
- **A candidate sees nothing new.** The setup file is the owner's, and no part of its text reaches a body.
- **The parser reads one file.** The language has no include, no variable and no expression. Only `simulate` and
  `baseline` name other files, with the same checks as today.

## Compatibility

- **Setup files:** every TOML file keeps working, with the same plan hash. The one exception is a TOML file whose name
  already ends in `.sporo`. It now gets the "wrong form" error, and a new name fixes it.
- **Plans, stores, runs, fossils and bundles:** no change. An old fossil replays as before, because its plan is stored.
  A run that was started from TOML can go on from the language file with the same plan.
- **CLI:** no new command, and the usage does not change. New error codes are added at the end.
- **Later levels:** a new key brings its own form, by RFC. A Level 1 file stays valid within a major version.

## Alternatives

| Alternative | Why it lost |
|---|---|
| Do nothing: keep TOML only | The cheapest choice, and it blocks nothing: AC-M1-26 is outside the MVP 1 exit criteria. It loses because D-38 already chose a language form, and genes and score lines are hard to read in TOML. If time is short, delay this RFC rather than cut it down. |
| The sketch's phrases for `breed`, such as `parents top 20% per niche` | They read well, but each needs its own words to learn, and `per niche` has no key. See Resolved question 3. |
| Free sentences, with a table of known ones | It looks like English but accepts only a few sentences. Every near miss is a puzzle. R-LANG-08 refuses it. |
| Indentation that carries meaning | A tab or a pasted line could change the meaning. The first word already says where a line belongs. |
| `key = value` lines | Too close to TOML to be worth a second form. |
| Turning the language into TOML text, then using the TOML reader | Line numbers would point into text that the owner never wrote. |
| Telling the forms apart by content | A broken file would get errors from the wrong parser. That is a guess. |
| A `--language` flag | One more thing to forget. The file name already says it. |
| A parser library or a parser generator | A new dependency and less control over messages, for a grammar of single lines. |
| YAML or JSON as the second form | No easier to read than TOML, and not what D-38 asks for. |

## Resolved questions

The maintainer settled all three on 2026-12-23.

1. **A version line.** Decided: none in Level 1. The engine version decides, as for TOML. `docs/architecture/04` §8.2
   expected a `sporo` line, but it would be a form without a TOML key, which D-38 rules out. If a later level needs one,
   a file without it is Level 1.
2. **The file extension.** Decided: `.sporo`. The project store is a folder with the same name, and the two cannot clash
   in the CLI or in git.
3. **Key names or phrases in `breed`.** Decided: key names, such as `parents_top_pct 20`. The TOML docs, the errors and
   the plan then all use the same word.

## Unresolved questions

None. Both habitats exist, as the MVP plan asked. Before acceptance, `mutate_step_pct` (RFC 0006) got its form.
