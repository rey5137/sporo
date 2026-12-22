# LOCM inputs

From the project root, regenerate both ignored files in `habitats/locm/out/` with Python 3.12 or newer.

```sh
python3 -I habitats/locm/export.py
sporo promotion import-log --public-only
sporo inputs import --split train habitats/locm/out/train.jsonl
sporo inputs import --split promotion habitats/locm/out/promotion.jsonl
sporo habitat check examples/cardgame.toml
```

Promotion rows go to `.sporo/vault/`. After a search, `sporo run` tests its best candidate on them once. Build the
workspace so `sporo-judge-runner` is next to `sporo`. A store imported before the vault existed needs the promotion
import again.

A pass writes the candidate to `fossils/<simulator>-<id>.toml` as a proposed fossil. Commit that file yourself. A bundle
also holds everything the check needs, so it can be checked without this project:

```sh
sporo fossil check fossils/bot_matches-<id>.toml
sporo fossil export fossils/bot_matches-<id>.toml out.sporo-bundle
sporo fossil check out.sporo-bundle
```

Each test spends its set. The engine's tests are not in the exporter's log, so name the next promotion seed yourself:
the last one plus 1. Seed 3 is the default, so the second set is seed 4.

```sh
python3 -I habitats/locm/export.py --seed 4
sporo inputs import --split promotion habitats/locm/out/promotion.jsonl
```

The seed must be at least 3. The exporter refuses a seed whose set is public or in the given log. Import before the
next run. A run that was already tested still prints its own result.

With a private MVP 0 log, pass its path to the exporter and use
`sporo promotion import-log fossils/promotion_tests.toml` in place of the public-only command.
Import history separately so train import never needs promotion access. The immutable public marker uses candidate
`mvp0` and verdict `public`. Historical candidates use `mvp0/<genome_hash>`.

Train retains seed 1. The public seed 2 set is spent. Seed 3 is the first fresh set with no private log
(`eab1d00f2c6d6bd97f6c8a886273c09413571602e9cf2fe25f134ca596f4c919`).
Each row carries its MVP 0 set hash. Unit ids hash the ordered card bytes since deck numbers restart in each set.

## The card search in CI

The workflow "Card search" runs `examples/cardgame_short.toml` with one and with four workers and compares the two
stores (D-85). Start it by hand, or push the branch `card-search` while the workflow is not on `main`. Its promotion
file is deleted before the search, so no promotion test runs there. Each job uploads its `.sporo/` as `store-1` or
`store-4`, also when it fails or runs out of time. To go on from those stores, start it by hand with the run's id as
`resume_run_id`.

Test the downloaded store once, locally, with CPython 3.12.10 (`python3` in `PATH`; it is part of the run's identity)
and the same commit. Put the artifact's files in `.sporo/` of a clean checkout, then import the promotion rows and run.
The finished search is not repeated, and only the promotion test is added:

```sh
cargo build --release --workspace --manifest-path engine/Cargo.toml
python3 -I habitats/locm/export.py
engine/target/release/sporo promotion import-log --public-only
engine/target/release/sporo inputs import --split promotion habitats/locm/out/promotion.jsonl
engine/target/release/sporo run examples/cardgame_short.toml
```

The test spends the set, so keep that store.
