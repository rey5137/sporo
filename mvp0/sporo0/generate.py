"""Offline input generation (D-49, R-M0-04, R-M0-16)."""

from pathlib import Path
from tempfile import TemporaryDirectory

from .inputs import STYLES, Deck, Inputs, Pairing, schedule
from .sim import PUBLISHED, play_style
from .streams import Stream, inputs_key


def _pool(kind: str | None = None) -> list[int]:
    return sorted(c.id for c in PUBLISHED if kind is None or c.kind == kind for _ in range(2))


def generate(name: str, seed: int) -> Inputs:
    stream = Stream(inputs_key(name, seed))
    train = generate("train", 1) if name == "promotion" else None
    seen = {d.cards for d in train.decks} if train else set()
    seeds = {p.match_seed for p in train.pairings} if train else set()
    creatures = _pool("creature")
    draws = {"combo": ((_pool("itemGreen"), 10), (creatures, 20)), "fast": ((creatures, 30),), "slow": ((_pool(), 30),)}
    decks = []
    for style in STYLES:
        for _ in range(20 if train else 10):
            while True:
                cards = []
                for template, n in draws[style]:
                    pool = template.copy()
                    cards.extend(pool.pop(stream.below(len(pool))) for _ in range(n))
                ids = tuple(sorted(cards))
                try:
                    actual = play_style(ids)
                except ValueError:
                    continue
                if actual == style and ids not in seen:
                    break
            seen.add(ids)
            decks.append(Deck(len(decks), style, ids))
    pairs = []
    for a, b, first in schedule(name):
        match_seed = stream.u64()
        while match_seed in seeds:
            match_seed = stream.u64()
        seeds.add(match_seed)
        pairs.append(Pairing(a, b, first, match_seed))
    return Inputs(name, seed, tuple(decks), tuple(pairs))


def regenerate(root: Path) -> None:
    # TODO(R-M0-17): preserve earlier sets and advance the promotion seed for fresh attempts.
    for name, seed in (("train", 1), ("promotion", 2)):
        directory = root / name
        directory.mkdir(parents=True, exist_ok=True)
        with TemporaryDirectory(dir=directory) as tmp:
            for file, data in zip(("decks.toml", "pairings.toml"), generate(name, seed).encode(), strict=True):
                target = Path(tmp) / file
                target.write_bytes(data)
                target.replace(directory / file)
