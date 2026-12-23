# RFC 0005 — A game brings its own gene names

- **Status:** accepted (2026-12-23, by the maintainer)
- **Affects:** R-LANG-02, R-LANG-05, R-CORE-19; D-17, D-65, D-71, D-88 item 8; AC-M1-11, AC-M1-25, AC-M1-36; FF-12;
  the simulator manifest (two optional keys). No setup-file key changes.
- **Discussion:** to be opened

## Summary

A simulator manifest may list the game's own item kinds, tables and gene ranges, in two new optional tables: `[tables]`
and `[genes]`. The engine then checks the setup file against these lists instead of the lists shipped inside the engine.
A designer of a new game no longer needs a change to Sporo. A game without the new tables works as today, with the same
hashes. The setup file, the plan, the fossil and the template component stay as they are.

## Motivation

The number-tuning template ships inside the engine binary. Its manifest, `templates/number-tuning/template.toml`, lists
every item kind in `[tables]` and every gene name with its range in `[rules]`. A setup file that names any other kind or
gene is refused with SP0066.

So each new game needs an edit to a file that ships with the engine. That breaks the promise of D-17: the designer
writes only the simulator, the measures and the setup file. It also has a cost for everyone else. Each edit changes the
template hash, so every other game gets new body hashes and new run ids.

The concrete case is the economy habitat. Before it could start, a commit had to add two kinds and four genes to the
shipped manifest and write the golden files again (D-88 item 8). A third game would need the same.

The component itself does not need these names. It gets items and genes, and puts each gene's value into the field with
that name. Only the manifest around it is closed.

## Design

### 1. The two new tables

The simulator is the program that reads the numbers. So its manifest is the place to say which numbers it reads:

```toml
# habitats/towers.sim.toml, next to the keys of RFC 0002 §2
[tables]                        # item kind -> table in the baseline file
tower = "towers"
enemy = "enemies"

[genes]                         # every number a setup may tune, and the widest range the simulator accepts
price = { min = 0, max = 500 }
range = { min = 1, max = 12 }
speed = { min = 1, max = 40 }
```

The setup file keeps its form. Its own bounds may be narrower:

```toml
genes = [
  { name = "price", each = "tower", min = 50, max = 300 },
  { name = "speed", each = "enemy", min = 5,  max = 20 },
]
```

Rules:

- A manifest has both tables or neither. An empty table is an error.
- Kinds, tables and gene names follow D-71. `min` and `max` are signed 64-bit integers, both inclusive, with `min` below
  `max`.
- `[tables]` is the kind-to-table mapping. It is written out, and there is still no pluralising rule (D-71).
- As today, each table in the baseline file must be named in `[tables]`, even if none of its numbers is a gene. A field
  that is not a gene must be an integer.
- The lists **replace** the shipped ones. They are never merged. So a later change to the shipped list cannot touch a
  game that has its own.
- Without the two tables, the shipped `[tables]` and `[rules]` apply, as today.

**The shipped lists are frozen.** They keep the names of the two first habitats, so the card setup and the economy setup
of RFC 0002 §7 work unchanged. No later game adds a name there.

### 2. How it works inside

The engine builds one template manifest for the game before it checks the setup file:

```
shipped template.toml:  format, name, world, sha256, toolchain, wasmtime  --+
                                                                            +--> the game's template manifest (format 1)
simulator manifest:     [tables], [genes] written as integer [rules]      --+
```

The result has exactly the shape of today's template manifest. Everything after this step stays the same: the setup
check, growth, the template hash and the fossil. This is what keeps the change small.

### 3. What catches a typo

Every command that reads a setup file finds the mistakes in the first table.

| Mistake | Error | Line |
|---|---|---|
| Unknown gene or kind in the setup, or a range too wide | SP0066 | the gene, in the setup file |
| Bad kind or table name in `[tables]` | SP0060 | the entry, in the simulator manifest |
| Bad gene name in `[genes]` | SP0061 | the same |
| `min` not below `max` in `[genes]` | SP0033 | the same |
| Unknown key, missing bound or mistyped bound in a gene | SP0002, SP0012, SP0011 | the same |
| One of the two tables is missing or empty | SP0012 | the table, or line 1 if it is missing |

`sporo plan check` does not find these two. `sporo habitat check` does, and gives no line:

| Mistake | Error |
|---|---|
| The same wrong gene name in both files, but not in the baseline | SP0064 with the path, such as `towers.1.pryce` |
| A wrong table name in `[tables]` | SP0064 `unknown table towers` |

- A typo in the setup file alone gives the same code and line as today.
- No new code is needed. The message and the help text of SP0066 change, because they speak of "number-tuning" lists.
  The new message names the simulator and the gene.
- The second table is as strong as today. A name in the shipped list that the baseline lacks is found at the same step,
  with the same code. `sporo run` reports it with SP0074. Resolved question 3 improves this later.
- A gene that the baseline has but the simulator never reads is not found. It is not found today either. Such a gene
  only wastes search effort.

### 4. What enters which hash

| Hash | What enters it | Effect of adding `[tables]` and `[genes]` to a manifest |
|---|---|---|
| Template | the canonical game manifest of §2 and the component | that game gets its own template hash |
| Plan | the raw bytes of the simulator manifest, as today | changes, as for any edit of this file |
| Genome | paths and values only (D-71) | none |
| Body | template, baseline and genome | changes with the template hash |
| SimId | listed files, name, version and settings, as today | none |
| MeasureId | judging files, units, measures and checks, as today | none |

- **No existing hash changes.** A game without the new tables gets the shipped manifest as it is.
- `[tables]` and `[genes]` stay out of SimId. They do not change what the simulator answers for given numbers. A result
  is stored under the tuned numbers and the case, so it can be reused after a range changes.
- The template hash covers the meaning of the lists, not their spelling. A comment or another order does not change it.

### 5. Two games with one gene name

Two games may use the same gene name with different ranges, because each game has its own list. Within one game a name
has one range for all kinds, as today. This costs nothing now: a setup file already refuses the same gene name twice
(SP0032), even for two kinds. The setup's own bounds can narrow the range.

### 6. Choice genes: left out

The shipped manifest has one choice gene, `color`. It exists for the template's own test, `sporo template test`. No
setup file can use a choice gene: a gene needs `min` and `max` (R-LANG-05), and SP0066 refuses a rule that is not an
integer. Breeding also needs integer genes (D-73).

Choice genes need a setup form, a mutation rule and a language form. That is a separate RFC. `{ from = [...] }` in
`[genes]` stays free for it, and is an unknown key until then. One effect: a game with its own lists cannot have a text
field in its baseline file. Today only `color` can hold text.

### 7. The language, Level 1 (RFC 0004)

The grammar needs no new form. RFC 0004 gives one form to each setup key, and no setup key changes. The simulator
manifest keeps its own TOML format there.

### 8. Cost

**Code.** A throwaway prototype changed about 100 lines in six files:

- `sporo-plan`: read and check the two tables, and build the game's manifest;
- `sporo`: hand that manifest to the setup check and to growth, in place of the shipped text;
- `sporo` and `sporo-engine`: `why`, `diff` and `debug` find the game's manifest (see Compatibility).

`sporo-grow`, the component, the plan reader, the fossil format, the store and the judge do not change.

**Tests.**

- AC-M1-11: both example setups keep their plan hash, and the golden runs and golden fossil keep their bytes.
- A game with new kinds and genes runs from import to a passed fossil, with no change to the shipped template.
- `sporo fossil check` accepts that fossil after its simulator manifest was edited and after it was deleted.
- `why`, `diff` and `debug` work on that run, and refuse it once the manifest has changed.
- One refusal for each row of §3, with code, file and line.
- AC-M1-36: a manifest round-trips with and without the tables, and with a bound of 2^53 or more.
- AC-M1-05: adding or changing the tables keeps SimId and MeasureId.
- Two manifests give one gene name different ranges, and each setup is checked against its own.

**Spec edits on acceptance.**

- **R-LANG-02:** the check uses the game's lists if the simulator manifest has them, else the template's.
- **R-LANG-05:** the mapping of `each` to a table may come from the simulator manifest.
- **R-CORE-19:** the manifest may also list kinds, tables and genes, and they are not in SimId.
- **`reference/92`:** a new decision, which closes D-88 item 8 and adds to D-65 and D-71.
- **AC-M1-25 and FF-12:** a new game's gene names come in its own simulator manifest. The economy keeps its shipped
  names.
- **`engine/20` §2:** for number tuning, the gene list may come from the game.
- **`docs/architecture/03` §6.2:** it says that the gene list "is filled from the setup file's `[seed]` table". It
  should name the simulator manifest instead.

## Determinism and safety

- **No random choice is added.** Building the game's manifest is a pure function of two files.
- **A candidate can do and see nothing new.** The component gets the same two lists, items and genes, with the same
  sandbox limits. It never gets the manifest or a range. A candidate is still a set of numbers inside the setup's
  bounds, and it cannot change a list.
- **Every check on the component's output stays.** The item count, tables, ids and field names must be unchanged. Each
  gene's field must hold exactly the gene's value. Every other field must hold its baseline value. None of these checks
  depends on which names are in the list.
- **The owner's files gain no new power.** The lists hold only names and integers. The pins, the world and the
  component's hash always come from the engine.
- **The sandbox limit stays too.** The component's work grows with items times genes. In a test with three genes for
  each item, 160 items grew and 170 ran out of fuel. The card game has 116 items. Today's closed list hides this limit;
  an open one lets a larger game meet it. It fails at `sporo habitat check`, before any search. Raising the limit or
  making the component faster changes other hashes, so it is not part of this RFC.

## Compatibility

- **Setup files, plans, stores and runs:** no change for any game without the new tables. An unfinished run goes on, and
  a finished run gives the same result when it is run again.
- **Formats.** The template manifest stays format 1, because its shape does not change. The simulator manifest stays
  format 1 and gains optional keys, as `summarize_input` did (D-78). An older engine refuses the new keys by name
  (SP0002), so it cannot misread them.
- **Old fossils** hold their own template manifest and component. They check as before.
- **New fossils** also hold the game's template manifest. So a check needs neither the simulator manifest nor a store.
  The fossil format stays 1, and an engine from before this change can check such a fossil.
- **`why`, `diff` and `debug`** build the template from the running engine today. For a game with its own lists they
  need the game's manifest too. They read it from `habitats/`, and use it only if its bytes match the hash in the run's
  plan. `sporo debug` with a case already does this. If the file has changed, they refuse with SP0077. Restoring the
  file from git fixes it. A game on the shipped lists does not need the file, as today.
- **Moving an existing game to its own lists** is possible, but it starts a new run: the plan and template hashes
  change. Nothing asks for it.

## Alternatives

The options are:

- **A** (chosen): the simulator manifest declares the lists.
- **B:** the template accepts any integer gene.
- **C:** a project brings its own template manifest.
- **D:** do nothing, and keep adding names to the shipped manifest.

| | A | B | C | D |
|---|---|---|---|---|
| Kind-to-table mapping | simulator manifest | a new setup key | project's file | shipped file |
| Typo in a setup gene name | SP0066 | needs a new check | SP0066 | SP0066 |
| Template and body hash of other games | same | change once | same | change with each new game |
| Plan hash of a setup that uses it | changes with the manifest | changes with the new key | same | same |
| Plan hash of other setups | same | same | same | same |
| Genome hash, SimId | same | same | same | same |
| Template manifest format | 1 | 2 | 1 | 1 |
| Old fossils still check | yes | yes, if format 1 is still read | yes | yes |
| Today's engine checks a new fossil | yes | no | yes | yes |
| New form in RFC 0004 | none | one | none | none |
| The designer writes | a line for each kind and gene | one key for each gene | a fourth file | an engine change |

- **B, any integer gene.** The setup's `each`, `min` and `max` would be the only bounds. This is the least to write. But
  nothing states what the simulator accepts, so a wrong gene name passes the list check. The mapping still needs a home.
  If it is in the setup, the plan gets a new field, and older engines cannot read such a plan. There is a smaller form:
  build the game's manifest from the setup's own genes, with only `[tables]` in the simulator manifest. It keeps format
  1, but each change of a bound in a setup then changes the template hash. See Resolved question 1.
- **C, a template manifest in the project.** It describes the shipped component. It needs the least code, because the
  engine already takes the manifest as text. But the file must repeat the component's hash and the exact Wasmtime and
  toolchain versions. The designer would have to update these with each engine release, and a mistake gives an error
  about pins. It is also a fourth file to write, which D-17 rules out.
- **D, do nothing.** It costs no code, and it is safe. But each new game needs a change to the engine, and each change
  gives all other games new template and body hashes. This is fine for two games made here, and not for games made by
  others.
- **A, but merge the game's list into the shipped one.** Then a new shipped name could clash with a game's name, and the
  game's hash would depend on names it does not use.

## Resolved questions

The maintainer settled all three on 2026-12-23.

1. **What the simulator manifest holds.** Decided: the kind-to-table mapping and the gene ranges. It costs one line for
   each gene, keeps the typo check with its line, and lets the simulator's author say what the program accepts.
2. **Where `why`, `diff` and `debug` find the lists.** Decided: in the unchanged simulator manifest. A copy in the store
   for each run can be added later.
3. **Comparing each gene with the baseline file in `sporo plan check`.** Decided: yes, as a separate change. It gives the
   second table of §3 a line, helps every game and needs no new format.

The change is built after the economy run (R-M1-06), so that no engine change touches its frozen inputs. The size limit
under Determinism and safety is a separate task.

## Unresolved questions

None.
