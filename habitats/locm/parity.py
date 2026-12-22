"""Independent reference for the train parity sample (AC-M1-07)."""

import json
import sys
import tomllib
from pathlib import Path

habitats = Path(__file__).resolve().parents[1]
legacy = habitats.parent / "mvp0"
sys.path.insert(0, str(legacy))

from sporo0.inputs import load_train  # noqa: E402
from sporo0.sim import PUBLISHED, play_match  # noqa: E402


def reference(stride):
    manifest = tomllib.loads((habitats / "bot_matches.sim.toml").read_text())
    for file in ("sim.py", "streams.py", "locm/__init__.py"):
        assert f"../mvp0/sporo0/{file}" in manifest["simulator"]["files"]
    train = load_train(legacy / "data/train")
    for pair in train.pairings[::stride]:
        winner, turns = play_match(
            PUBLISHED, train.decks[pair.deck_a].cards, train.decks[pair.deck_b].cards, pair.first, pair.match_seed
        )
        yield {"winner": winner, "turns": turns}


if __name__ == "__main__":
    print(json.dumps(list(reference(int(sys.argv[1])))))
