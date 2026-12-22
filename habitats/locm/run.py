"""LOCM protocol adapter (AC-M1-07)."""

import sys
from dataclasses import replace
from pathlib import Path

here = Path(__file__).resolve().parent
root = here.parents[1]
sys.path[:0] = [str(here), str(root / "sdk/python"), str(root / "mvp0")]

import measures  # noqa: E402, F401
import sporo_sim as sdk  # noqa: E402

from sporo0.sim import PUBLISHED, play_match  # noqa: E402

loaded = None, ()


def tuned_cards(tuned):
    """The card list for `tuned`, built once per load: rebuilding it for each match cost more than the match."""
    global loaded
    if loaded[0] is not tuned:
        loaded = (
            tuned,
            tuple(
                replace(card, **tuned["creatures"][str(card.id)]) if card.kind == "creature" else card
                for card in PUBLISHED
            ),
        )
    return loaded[1]


@sdk.simulate
def simulate(tuned, case, seed):
    winner, turns = play_match(tuned_cards(tuned), *case["decks"], case["first"], seed)
    return {"winner": winner, "turns": turns}


sdk.run(here.parent / "bot_matches.sim.toml")
