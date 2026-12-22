"""Rebuild both JSONL files with python3 -I habitats/locm/export.py [promotion_tests.toml]."""

import json
import sys
import tomllib
from hashlib import sha256
from pathlib import Path

here = Path(__file__).resolve().parent
mvp = here.parents[1] / "mvp0"
sys.path.insert(0, str(mvp))

from sporo0.generate import generate  # noqa: E402
from sporo0.inputs import load_train, parse_inputs  # noqa: E402


def rows(inputs):
    digest = inputs.set_hash
    ids = [sha256(bytes(d.cards)).hexdigest() for d in inputs.decks]
    for i, pair in enumerate(inputs.pairings):
        numbers = [pair.deck_a, pair.deck_b]
        yield {
            "case": sha256(f"{digest}/{i}".encode()).hexdigest(),
            "split": inputs.name,
            "seed": str(pair.match_seed),
            "units": [{"id": ids[n], "tags": {"play_style": inputs.decks[n].style}} for n in numbers],
            "input": {
                "set_hash": digest,
                "numbers": numbers,
                "ids": [ids[n] for n in numbers],
                "decks": [inputs.decks[n].cards for n in numbers],
                "first": pair.first,
            },
        }


def export(directory, log=None):
    train = load_train(mvp / "data/train")
    old = mvp / "data/promotion"
    public = parse_inputs(((old / "decks.toml").read_bytes(), (old / "pairings.toml").read_bytes()), "promotion", train)
    spent = {public.set_hash}
    if log:
        spent.update(row["promotion_hash"] for row in tomllib.loads(log.read_text())["tests"])
    seed = 3
    while (fresh := generate("promotion", seed)).set_hash in spent:
        seed += 1
    parse_inputs(fresh.encode(), "promotion", train)
    directory.mkdir(parents=True, exist_ok=True)
    for inputs in (train, fresh):
        with (directory / f"{inputs.name}.jsonl").open("w", encoding="utf-8") as stream:
            for row in rows(inputs):
                print(json.dumps(row, sort_keys=True, separators=(",", ":")), file=stream)


if __name__ == "__main__":
    export(
        Path(sys.argv[2]) if len(sys.argv) > 2 else here / "out",
        Path(sys.argv[1]) if sys.argv[1:] and sys.argv[1] else None,
    )
