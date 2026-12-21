# RFC 0001 — A format version in every fossil file

- **Status:** accepted (2026-12-21, by the maintainer)
- **Affects:** the fossil file (`docs/spec/engine/22-interfaces.md` §4, R-IFC-07, R-IFC-09; `docs/spec/mvp0/30-python-test.md`
  R-M0-08), AC-M0-12
- **Discussion:** to be opened

## Summary

Every fossil file gets a top-level `format` key, an integer that starts at `1`. A reader checks it first and refuses
a version it does not know, naming it. This applies to the MVP 0 fossil (`sporo0`) and to the engine's fossil from
MVP 1.

## Motivation

R-IFC-09 says every persisted format carries its own version, and that a later engine replays every fossil format a
release has written. The fossil file has no version key today: R-M0-08 records the `sporo0` version instead, and the
`engine/22` §4 example has none. A tool version is not a format version: two releases can write the same format, and
one release can change it. Without a key, a reader can only guess the layout from the keys present, and a fossil
written by MVP 0 cannot be told apart from an engine fossil by anything but shape.

No fossil exists yet, so adding the key now costs nothing. Adding it after fossils are committed means every reader
must handle files with and without it, forever (R-IFC-09 forbids rewriting a fossil).

## Design

The key is the first key of the `[fossil]` table:

```toml
[fossil]
format = 1
id = "..."
```

- `format` is a positive integer. It names the layout of the whole file: tables, keys, their types and meaning.
- A change that a reader of the old format would misread (a key renamed, removed, retyped or given a new meaning)
  raises `format` by one and needs an RFC (R-REL-09). Adding an optional key that old readers may ignore does not.
- A reader reads `format` before anything else. An unknown or missing value is an error naming the file and the value;
  it never falls back to guessing.
- MVP 0 writes `format = 1` for its own layout (R-M0-08). The engine's fossil starts its own sequence under a different
  table name or a `kind` key, decided when MVP 1's fossil is specified; it never reuses MVP 0's numbers for another
  layout. The `sporo0` version stays recorded separately.

Spec changes on acceptance: R-M0-08 adds `format = 1`; R-IFC-07's example adds it; R-IFC-09 drops "The MVP 0 fossil
records the `sporo0` version instead"; AC-M0-12 adds "a fossil with an unknown `format` is refused, naming it".

## Determinism and safety

The key is a constant, so it adds no randomness and changes no score. The fixed key order of R-M0-08 puts it first.
Refusing unknown versions removes a silent misread, which would break replay (INV-1) without an error.

## Compatibility

Nothing breaks: no fossil exists yet. From acceptance on, every fossil carries the key, and every later reader keeps
reading `format = 1` (R-IFC-09).

## Alternatives

- **Keep only the tool version.** Ties the layout to releases, and makes a reader map release ranges to layouts.
- **Infer the layout from the keys present.** Fragile, and silent when it guesses wrong.
- **Do nothing until MVP 1.** Every MVP 0 fossil would then lack the key, and readers would carry a "no key" case
  forever.

## Unresolved questions

How the engine's fossil marks its own sequence (a different table or a `kind` key) is decided with MVP 1's fossil
spec, by the maintainer.
