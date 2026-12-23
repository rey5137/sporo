"""Wide card sets, every pair played twice: 120 train decks (D-87) and 300 promotion decks (D-91). The simulator never
loads this file, so SimId stays."""

from hashlib import sha256
from itertools import combinations

from sporo0.generate import _pool, generate
from sporo0.inputs import STYLES, Deck, Inputs, Pairing
from sporo0.sim import play_style
from sporo0.streams import Stream

TRAIN_SEED = 1
FIRST_PROMOTION_SEED = 4  # seeds 2 and 3 are public or spent
PER_STYLE = {"train": 40, "promotion": 100}
TRAIN_HASH = "9da2941ef8f19c2f89522dae853737cd0fdb1c5e1f78cd651831698c71deeb22"


def earlier():
    """The sets of 30 and 60 decks that no wide promotion deck may equal: train, public seed 2 and spent seed 3."""
    return generate("train", 1), generate("promotion", 2), generate("promotion", 3)


def wide(name, seed, excluded=()):
    """Draw one set from its own stream in a fixed order: combo, fast and slow decks, then the match seeds in pairing
    order. A deck or match seed that an excluded set or an earlier slot holds is rejected after all its draws, and the
    same slot is drawn again. All excluded sets are complete before the first draw."""
    raw = name.encode()
    key = sha256(b"locm/wide/v1\0" + len(raw).to_bytes(1) + raw + seed.to_bytes(8)).digest()
    stream = Stream(key)
    seen = {deck.cards for inputs in excluded for deck in inputs.decks}
    seeds = {pair.match_seed for inputs in excluded for pair in inputs.pairings}
    creatures = _pool("creature")
    draws = {"combo": ((_pool("itemGreen"), 10), (creatures, 20)), "fast": ((creatures, 30),), "slow": ((_pool(), 30),)}
    decks = []
    for style in STYLES:
        for _ in range(PER_STYLE[name]):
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
    for a, b in combinations(range(len(decks)), 2):
        for first in (0, 1):
            match_seed = stream.u64()
            while match_seed in seeds:
                match_seed = stream.u64()
            seeds.add(match_seed)
            pairs.append(Pairing(a, b, first, match_seed))
    return Inputs(name, seed, tuple(decks), tuple(pairs))
