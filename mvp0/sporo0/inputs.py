"""Canonical input records and train access (D-49, R-M0-04, R-M0-10)."""

import tomllib
from collections.abc import Iterator
from dataclasses import dataclass
from hashlib import sha256
from itertools import combinations
from pathlib import Path

from .config import read_guarded_bytes, train_safe_path
from .sim import play_style

STYLES = ("combo", "fast", "slow")
TRAIN_SET_HASH = "21b33519677bd62737bbdc6b2be589ec8b49acc840129373d434e337548ff20a"


@dataclass(frozen=True)
class Deck:
    id: int
    style: str
    cards: tuple[int, ...]


@dataclass(frozen=True)
class Pairing:
    deck_a: int
    deck_b: int
    first: int
    match_seed: int


def schedule(name: str) -> Iterator[tuple[int, int, int]]:
    size, repeats = (30, 8) if name == "train" else (60, 6)
    for a, b in combinations(range(size), 2):
        for r in range(repeats):
            yield a, b, r % 2


@dataclass(frozen=True)
class Inputs:
    name: str
    seed: int
    decks: tuple[Deck, ...]
    pairings: tuple[Pairing, ...]

    def encode(self) -> tuple[bytes, bytes]:
        header = f'version = 1\nset = "{self.name}"\nset_seed = "{self.seed}"\n'
        decks = "".join(
            f'\n[[decks]]\nid = {d.id}\nstyle = "{d.style}"\ncards = [{", ".join(map(str, d.cards))}]\n'
            for d in self.decks
        )
        pairs = "".join(
            f"\n[[pairings]]\ndeck_a = {p.deck_a}\ndeck_b = {p.deck_b}\n"
            f'first = {p.first}\nmatch_seed = "{p.match_seed}"\n'
            for p in self.pairings
        )
        return (header + decks).encode(), (header + pairs).encode()

    @property
    def set_hash(self) -> str:
        return hash_inputs(self.encode())


def hash_inputs(raw: tuple[bytes, bytes]) -> str:
    """D-49 set identity, also available before parsing for R-M0-17 refusals."""
    return sha256(b"".join(len(b).to_bytes(8) + b for b in raw)).hexdigest()


def _seed(value: str) -> int:
    if not isinstance(value, str) or not value.isdecimal() or int(value) >= 2**64:
        raise ValueError("invalid unsigned seed")
    return int(value)


def _integer(value: object) -> int:
    if type(value) is not int:
        raise ValueError("expected integer")
    return value


def parse_inputs(raw: tuple[bytes, bytes], name: str, excluded: Inputs | None = None) -> Inputs:
    try:
        d, p = (tomllib.loads(b.decode()) for b in raw)
        seed = _seed(d["set_seed"])
        decks = tuple(Deck(_integer(row["id"]), row["style"], tuple(row["cards"])) for row in d["decks"])
        pairs = tuple(
            Pairing(_integer(row["deck_a"]), _integer(row["deck_b"]), _integer(row["first"]), _seed(row["match_seed"]))
            for row in p["pairings"]
        )
    except (KeyError, TypeError, ValueError) as error:
        raise ValueError("invalid input records") from error
    result = Inputs(name, seed, decks, pairs)
    if (seed != 1 if name == "train" else seed < 2) or raw != result.encode():
        raise ValueError("noncanonical inputs or wrong header")
    seen = {deck.cards for deck in excluded.decks} if excluded else set()
    count = 10 if name == "train" else 20
    if len(decks) != 3 * count:
        raise ValueError("wrong deck count")
    for i, deck in enumerate(decks):
        if deck.id != i or deck.style != STYLES[i // count] or deck.style != play_style(deck.cards):
            raise ValueError("invalid deck id or style")
        if deck.cards != tuple(sorted(deck.cards)) or deck.cards in seen:
            raise ValueError("unsorted or duplicate deck")
        seen.add(deck.cards)
    seeds = {pair.match_seed for pair in excluded.pairings} if excluded else set()
    for pair, expected in zip(pairs, schedule(name), strict=True):
        if (pair.deck_a, pair.deck_b, pair.first) != expected or pair.match_seed in seeds:
            raise ValueError("invalid pairing or duplicate seed")
        seeds.add(pair.match_seed)
    return result


def load_train(path: Path) -> Inputs:
    directory = train_safe_path(path)
    raw = (
        read_guarded_bytes(train_safe_path(directory / "decks.toml")),
        read_guarded_bytes(train_safe_path(directory / "pairings.toml")),
    )
    digest = hash_inputs(raw)
    try:
        inputs = parse_inputs(raw, "train")
        if digest != TRAIN_SET_HASH:
            raise ValueError("does not match seed 1")
    except ValueError as error:
        raise ValueError(f"train set {digest}: {error}. Regenerate with uv run sporo0 inputs") from error
    return inputs
