"""Rebuild the JSONL files with python3 -I habitats/locm/export.py [--wide] [--train-only] [--seed N] [log]."""

import argparse
import json
import sys
import tomllib
from hashlib import sha256
from pathlib import Path

here = Path(__file__).resolve().parent
mvp = here.parents[1] / "mvp0"
sys.path[:0] = [str(here), str(mvp)]

import wide  # noqa: E402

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


def export(directory, log=None, chosen=None, wide_sets=False, train_only=False):
    if wide_sets:
        train = wide.wide("train", wide.TRAIN_SEED)
        if train.set_hash != wide.TRAIN_HASH:
            sys.exit(f"wide train set {train.set_hash} is not the committed {wide.TRAIN_HASH}")
    else:
        train = load_train(mvp / "data/train")
    sets = [train]
    if not train_only:
        sets.append(promotion(train, log, chosen, wide_sets))
    directory.mkdir(parents=True, exist_ok=True)
    if train_only:
        (directory / "promotion.jsonl").unlink(missing_ok=True)
    for inputs in sets:
        with (directory / f"{inputs.name}.jsonl").open("w", encoding="utf-8") as stream:
            for row in rows(inputs):
                print(json.dumps(row, sort_keys=True, separators=(",", ":")), file=stream)


def promotion(train, log, chosen, wide_sets):
    old = mvp / "data/promotion"
    if wide_sets:
        excluded = (train, *wide.earlier())
        draw, first = lambda seed: wide.wide("promotion", seed, excluded), wide.FIRST_PROMOTION_SEED
        spent = set()
    else:
        public = parse_inputs(
            ((old / "decks.toml").read_bytes(), (old / "pairings.toml").read_bytes()), "promotion", train
        )
        draw, first = lambda seed: generate("promotion", seed), 3
        spent = {public.set_hash}
    if log:
        spent.update(row["promotion_hash"] for row in tomllib.loads(log.read_text())["tests"])
    seed = chosen or first
    while (fresh := draw(seed)).set_hash in spent:
        if chosen:
            sys.exit(f"seed {chosen} is spent")
        seed += 1
    if not wide_sets:
        parse_inputs(fresh.encode(), "promotion", train)
    return fresh


def promotion_seed(text):
    seed = int(text)
    if seed < 3:
        raise ValueError
    return seed


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("log", nargs="?")
    parser.add_argument("directory", nargs="?", type=Path, default=here / "out")
    parser.add_argument("--seed", type=promotion_seed, help="promotion seed, at least 3, or 4 with --wide")
    parser.add_argument("--wide", action="store_true", help="120 train decks (D-87) and 300 promotion decks (D-91)")
    parser.add_argument("--train-only", action="store_true", help="write no promotion file and remove an earlier one")
    args = parser.parse_args()
    if args.wide and args.seed is not None and args.seed < wide.FIRST_PROMOTION_SEED:
        parser.error(f"--seed must be at least {wide.FIRST_PROMOTION_SEED} with --wide")
    export(args.directory, Path(args.log) if args.log else None, args.seed, args.wide, args.train_only)
