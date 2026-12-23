"""Write one set of players as JSONL: python3 -I habitats/economy/generate.py SET --seed N [--per-type N].

Each set draws from its own stream. Import refuses a player that another set holds (AC-M1-29).
"""

import argparse
import sys
from hashlib import sha256
from pathlib import Path

here = Path(__file__).resolve().parent
sys.path[:0] = [str(here.parents[1] / "sdk/python")]

from sporo_sim import Rng, canonical_json, encode_seed  # noqa: E402

PER_TYPE = {"train": (1000,), "tuning": (300,), "scratch": (1000,), "promotion": (1000, 3000)}
# Inclusive ranges. Only an idler looks away, so only an idler has an interval.
TRAITS = {
    "clicker": {"minutes": (20, 40), "interval": (0, 0), "clicks": (30, 60)},
    "idler": {"minutes": (120, 360), "interval": (20, 40), "clicks": (10, 10)},
    "planner": {"minutes": (60, 120), "interval": (0, 0), "clicks": (20, 40)},
}


def stream(name: str, seed: int) -> Rng:
    raw = name.encode()
    return Rng(sha256(b"economy/set/v1\0" + len(raw).to_bytes(1) + raw + seed.to_bytes(8)).digest())


def players(name: str, seed: int, per_type: int) -> list[dict]:
    """Draw every type in name order. A player is one case with one unit, and the content hash names both."""
    rng = stream(name, seed)
    rows = {}
    for kind, traits in TRAITS.items():
        for _ in range(per_type):
            player = {"type": kind}
            for trait, (low, high) in traits.items():
                player[trait] = low + rng.below(high - low + 1)
            luck = encode_seed(rng.word() << 32 | rng.word())
            key = sha256(b"economy/player/v1\0" + canonical_json({"input": player, "seed": luck})).hexdigest()
            rows[key] = {
                "case": key,
                # The engine knows two splits. Tuning and scratch players must never enter the vault.
                "split": "promotion" if name == "promotion" else "train",
                "seed": luck,
                "units": [{"id": key, "tags": {"player_type": kind}}],
                "input": player,
            }
    if len(rows) != per_type * len(TRAITS):
        raise ValueError(f"{name} seed {seed} draws a player twice")
    return list(rows.values())


def jsonl(rows: list[dict]) -> bytes:
    """The bytes of a set's file. freeze.py records their hash."""
    return b"".join(canonical_json(row) + b"\n" for row in rows)


def main(argv: list[str] | None = None, directory: Path = here / "out") -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("set", choices=PER_TYPE)
    parser.add_argument("--seed", type=int, required=True, help="the set's seed; there is no default")
    parser.add_argument("--per-type", type=int, help="players of each type, for a smaller set or the larger promotion")
    args = parser.parse_args(argv)
    if not 0 <= args.seed < 1 << 64:
        parser.error("--seed must be an unsigned 64-bit integer")
    per_type = PER_TYPE[args.set][0] if args.per_type is None else args.per_type
    if args.set == "promotion" and per_type not in PER_TYPE["promotion"]:
        parser.error("a promotion set holds 1000 or 3000 players of each type")
    if per_type < 1:
        parser.error("--per-type must be at least 1")
    text = jsonl(players(args.set, args.seed, per_type))
    directory.mkdir(parents=True, exist_ok=True)
    (directory / f"{args.set}.jsonl").write_bytes(text)


if __name__ == "__main__":
    main()
