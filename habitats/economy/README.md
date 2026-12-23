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
of their own, never to the store of a search. `freeze.py write` draws the promotion set once, in memory, to record its
hash. Nobody writes, reads or scores that set before the freeze commit (AC-M1-38).

`pilot.py` runs the checks that must pass before the freeze, on train and tuning players only. `pilot.md` records the
printed output of `all`, with the intro and the "Bytes" row added by hand. `random` is the second comparator. The number
of processes never changes a result.

```sh
python3 -I habitats/economy/pilot.py all --workers 4
python3 -I habitats/economy/pilot.py random --count N --seed S --workers 4 --out habitats/economy/out/random.toml
```

`random --out` writes the best genome to a new file. It exits with 1 if no genome passed the gates.

## Freeze

After any change to the simulator, the measures, the setup or the baseline, run the pilot again and update `pilot.md`
before `write`. The tool cannot see that the log is older than the change.

`freeze.py write` records every design input in `FREEZE.toml`: the hashes of the sources, the setup, the baseline, the
numbers and the pilot's log, the seed, size and hash of each set, the heuristic, N, sigma, delta and the Python version.
Run it with the `python3` on `PATH`, which is the one that the engine starts. Every seed is explicit. N, sigma and delta
must equal what the setup and `pilot.md` give, and `--per-type` is 3000 only when sigma is above 1. It refuses if a row
of the pilot has not passed, if a file differs from `HEAD`, if an unfrozen module could hide a frozen one, if two sets
share a player, if `FREEZE.toml` exists or if git history holds a freeze with the same promotion seed. So it needs a
full clone.

```sh
python3 -I habitats/economy/freeze.py write --train-seed A --tuning-seed B --scratch-seed C --promotion-seed D \
  --random-seed S --count N --sigma SIGMA --delta DELTA --per-type 1000
git add habitats/economy/FREEZE.toml && git commit
python3 -I habitats/economy/freeze.py check
```

`check` must pass before any search. It exits with 1 and names each input that no longer matches or that `HEAD` does not
hold. Run it with `--train` just before the import, so that the search gets the frozen train set:

```sh
python3 -I habitats/economy/generate.py train --seed A
python3 -I habitats/economy/freeze.py check --train habitats/economy/out/train.jsonl
sporo inputs import --split train habitats/economy/out/train.jsonl
```

A changed input needs a new freeze: delete `FREEZE.toml`, use a new promotion seed and start a new run,
since the old promotion set is spent (D-60).

`compare` prints the raw measures, the whole score and the gates of the baseline, the frozen heuristic and each given
genome, on scratch players only. It needs a committed freeze whose inputs still match, but it does not draw the frozen
sets again.

```sh
sporo why CANDIDATE > habitats/economy/out/best.txt
python3 -I habitats/economy/freeze.py compare --scratch-seed C --workers 4 \
  --genome random=habitats/economy/out/random.toml --genome best=habitats/economy/out/best.txt
```

A genome file is the whole output of `sporo why CANDIDATE`, or TOML lines such as `workers.1.cost_step = 12`. A gene
that it leaves out keeps its published number.

## Tests

With `pytest` on Python 3.12.10:

```sh
pytest -q habitats/economy/tests
```

`tests/reference.py` plays the rules second by second and must give the same final state as `economy.py`.
