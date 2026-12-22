# LOCM inputs

From the project root, regenerate both ignored files in `habitats/locm/out/` with Python 3.12 or newer.

```sh
python3 -I habitats/locm/export.py
sporo promotion import-log --public-only
sporo inputs import --split train habitats/locm/out/train.jsonl
sporo inputs import --split promotion habitats/locm/out/promotion.jsonl
sporo habitat check examples/cardgame.toml
```

With a private MVP 0 log, pass its path to the exporter and use
`sporo promotion import-log fossils/promotion_tests.toml` in place of the public-only command.
Import history separately so train import never needs promotion access. The immutable public marker uses candidate
`mvp0` and verdict `public`. Historical candidates use `mvp0/<genome_hash>`.

Train retains seed 1. The public seed 2 set is spent. Seed 3 is the first fresh set with no private log
(`eab1d00f2c6d6bd97f6c8a886273c09413571602e9cf2fe25f134ca596f4c919`).
Each row carries its MVP 0 set hash. Unit ids hash the ordered card bytes since deck numbers restart in each set.
