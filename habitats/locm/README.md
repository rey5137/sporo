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
