"""The body for card-game balance: `plan(input, genes) -> output` (D-55).

In MVP 0 the body is a plain Python function steered by the genes; from MVP 1 it is a WASM module (R-M0-03).
"""

from dataclasses import replace

from .config import Values
from .locm import Card


class PlanError(ValueError):
    """The body cannot plan this candidate (R-M0-12)."""


def plan(input: tuple[Card, ...], genes: tuple[Values, ...]) -> tuple[Card, ...]:
    """Apply one candidate's 348 genes in published creature id order."""
    if len(genes) != 116:
        raise PlanError("expected 116 creature triples")
    triples = iter(genes)
    cards = []
    for card in input:
        if card.kind == "creature":
            values = next(triples)
            card = replace(card, cost=values.cost, attack=values.attack, defense=values.defense)
        cards.append(card)
    return tuple(cards)
