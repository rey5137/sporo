"""AC-M0-20. From mvp0/ run 'uv run python tests/generate_null.py' to rebuild null_records.txt.

Use the first six decks per style of each D-49 set. For each pair use repeats 0,1 for the
baseline and 2,3 for the fixture-only opponent, preserving seat order with disjoint seeds.
Each row is the input seed, matches per deck, then two blocks of 18 wins in deck id order.
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from tempfile import TemporaryDirectory

from sporo0 import sim
from sporo0.generate import generate

RECORDS = Path(__file__).with_name("null_records.txt")
SEEDS = range(2, 202)


def generate_row(seed: int) -> bytes:
    inputs = generate("promotion", seed)
    decks = {d.id: d.cards for d in inputs.decks if d.id % 20 < 6}
    wins = [Counter(), Counter()]
    matches = [Counter(), Counter()]
    for index, pair in enumerate(inputs.pairings):
        a, b = pair.deck_a, pair.deck_b
        repeat = index % 6
        if a not in decks or b not in decks or repeat >= 4:
            continue
        side = repeat // 2
        winner, _ = sim.play_match(sim.PUBLISHED, decks[a], decks[b], pair.first, pair.match_seed)
        wins[side][(a, b)[winner]] += 1
        matches[side].update((a, b))
    assert all(counts[i] == 34 for counts in matches for i in decks)
    values = [seed, 34, *(counts[i] for counts in wins for i in sorted(decks))]
    return (" ".join(map(str, values)) + "\n").encode()


if __name__ == "__main__":
    with ProcessPoolExecutor(max_workers=4) as pool, TemporaryDirectory(dir=RECORDS.parent) as tmp:
        path = Path(tmp) / RECORDS.name
        path.write_bytes(b"".join(pool.map(generate_row, SEEDS)))
        path.replace(RECORDS)
