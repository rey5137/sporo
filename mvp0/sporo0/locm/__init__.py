"""Published LOCM 1.2 cards in id order (R-M0-14)."""

from dataclasses import dataclass
from importlib.resources import files


@dataclass(frozen=True, slots=True)
class Card:
    id: int
    name: str
    kind: str
    cost: int
    attack: int
    defense: int
    abilities: str
    health: int
    enemy_health: int
    draw: int


def load_cards() -> tuple[Card, ...]:
    cards = []
    for line in files(__package__).joinpath("cardlist.txt").read_text(encoding="utf-8").splitlines():
        number, name, kind, cost, attack, defense, abilities, health, enemy, draw, _ = line.split(" ; ", 10)
        cards.append(
            Card(
                int(number),
                name,
                kind,
                int(cost),
                int(attack),
                int(defense),
                abilities.replace("-", ""),
                int(health),
                int(enemy),
                int(draw),
            )
        )
    return tuple(cards)
