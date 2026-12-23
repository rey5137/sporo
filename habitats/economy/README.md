# Economy

A simulator of the rules and published numbers of Particle Clicker (D-88, RFC 0002 §10). One case is one player for 2
days. `numbers.json` holds the numbers by tier and the game's commit. An entry of `needs` is a table, a tier and a
count. An entry of `raises` is a table and a tier, or data per click.

**Modelled:** income each second, clicks, 11 research tiers, 8 worker tiers, 63 upgrades, price growth, the rule that
shows an item, and three types of player.

**Not modelled:** achievements, saves, names, texts and art. The game has no other effect on data, money or reputation.
A result says how these simulated players do on Sporo's own goals. It never says that the game is better.

**Licence:** the numbers are under the MIT License in `LICENSE-particle-clicker`.

Write a set to the ignored `habitats/economy/out/`. Every set needs an explicit seed. `--per-type` writes a smaller one.

```sh
python3 -I habitats/economy/generate.py train --seed 1
python3 -I habitats/economy/generate.py tuning --seed 1
sporo plan check examples/economy.toml
sporo habitat check examples/economy.toml --cases habitats/economy/out/tuning.jsonl
sporo inputs import --split train habitats/economy/out/train.jsonl
```

Tuning and scratch rows are marked `train`, since the engine knows only two splits. Give them to `--cases` or to a store
of their own, never to the store of a search. Generate the promotion set only after the freeze (AC-M1-38).

`pilot.py` runs the checks that must pass before the freeze, on train and tuning players only. `pilot.md` records the
printed output of `all`, with the intro and the "Bytes" row added by hand. `random` is the second comparator. The number
of processes never changes a result.

```sh
python3 -I habitats/economy/pilot.py all --workers 4
python3 -I habitats/economy/pilot.py random --count N --seed S --workers 4
```

Tests, with `pytest` on Python 3.12.10:

```sh
pytest -q habitats/economy/tests
```

`tests/reference.py` plays the rules second by second and must give the same final state as `economy.py`.
