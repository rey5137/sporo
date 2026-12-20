"""The body for card-game balance: `plan(input, senses) -> output`.

In MVP 0 the body is a plain Python function steered by the genes; from MVP 1 it is a WASM module (R-M0-03).
"""

from dataclasses import replace

from .config import Values
from .locm import Card


def plan(input: tuple[Card, ...], senses: tuple[Values, ...]) -> tuple[Card, ...]:
    """Apply one candidate's 348 genes in published creature id order."""
    if len(senses) != 116:
        raise ValueError("expected 116 creature triples")
    genes = iter(senses)
    cards = []
    for card in input:
        if card.kind == "creature":
            values = next(genes)
            card = replace(card, cost=values.cost, attack=values.attack, defense=values.defense)
        cards.append(card)
    return tuple(cards)
