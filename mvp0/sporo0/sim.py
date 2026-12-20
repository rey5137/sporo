"""LOCM 1.2 battle rules, ordered bots and match shuffles (R-M0-03, R-M0-10, R-M0-13, R-M0-15, R-M0-16)."""

import os
from collections import Counter, deque
from collections.abc import Sequence
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass, field
from itertools import repeat
from multiprocessing import get_context
from operator import attrgetter

from .locm import Card, load_cards
from .streams import Stream, match_key

PUBLISHED = load_cards()
type Deck = Sequence[int]
type Cards = tuple[Card, ...]


def play_style(deck: Deck) -> str:
    """Classify a fixed deck before tuning so mutations cannot change its bot."""
    if len(deck) != 30 or any(type(n) is not int or not 1 <= n <= 160 for n in deck) or max(Counter(deck).values()) > 2:
        raise ValueError("expected 30 published ids with at most two copies each")
    cards = [PUBLISHED[n - 1] for n in deck]
    creatures = [c for c in cards if c.kind == "creature"]
    if len(creatures) == 30 and sum(c.cost <= 3 for c in cards) >= 22:
        return "fast"
    if (
        sum(c.cost >= 5 for c in cards) >= 14
        and sum("G" in c.abilities for c in creatures) >= 6
        and sum(c.kind in ("itemRed", "itemBlue") for c in cards) >= 4
    ):
        return "slow"
    if (
        len(creatures) == 20
        and sum(c.kind == "itemGreen" for c in cards) == 10
        and sum(any(a in c.abilities for a in "LWD") for c in creatures) >= 10
    ):
        return "combo"
    raise ValueError("deck has no published play style")


@dataclass(slots=True, eq=False)
class _Copy:
    card: Card
    instance_id: int
    attack: int = field(init=False)
    defense: int = field(init=False)
    abilities: str = field(init=False)
    ready: bool = False
    attacked: bool = False

    def __post_init__(self) -> None:
        self.attack = self.card.attack
        self.defense = self.card.defense
        self.abilities = self.card.abilities

    def damage(self, amount: int, lethal: bool = False) -> int:
        if amount <= 0:
            return 0
        if "W" in self.abilities:
            self.abilities = self.abilities.replace("W", "")
            return 0
        self.defense = 0 if lethal else self.defense - amount
        return amount


@dataclass(slots=True)
class _Player:
    style: str
    deck: deque[_Copy]
    bonus: int
    hand: list[_Copy] = field(default_factory=list)
    lanes: tuple[list[_Copy], list[_Copy]] = field(default_factory=lambda: ([], []))
    health: int = 30
    rune: int = 25
    extra: int = 0
    mana: int = 0

    def damage(self, amount: int) -> None:
        self.health -= amount
        while self.rune > 0 and self.health <= self.rune:
            self.rune -= 5
            self.extra += 1

    def draw(self, count: int) -> None:
        for _ in range(count):
            if not self.deck:
                self.damage(self.health - self.rune)
            elif len(self.hand) == 8:
                break
            else:
                self.hand.append(self.deck.popleft())

    def start(self, turn: int) -> None:
        for lane in self.lanes:
            for creature in lane:
                creature.ready = True
                creature.attacked = False
        if turn > 1 and self.mana == 0:
            self.bonus = 0
        self.mana = min(turn, 12) + self.bonus
        if turn >= 51:
            self.deck.clear()
        self.draw(1 + self.extra)
        # Broken runes from missed draws do not give further draws next turn.
        self.extra = 0


def _deal(cards: Cards, deck: Deck, seat: int) -> _Player:
    style = play_style(deck)
    copies = deque(_Copy(cards[n - 1], 2 * i + seat + 1) for i, n in enumerate(deck))
    player = _Player(style, copies, seat)
    player.draw(4 + seat)
    return player


def _play(player: _Player, enemy: _Player, copy: _Copy, target: _Copy | None = None, lane: int = 0) -> None:
    card = copy.card
    player.hand.remove(copy)
    player.mana -= card.cost
    if card.kind == "creature":
        player.lanes[lane].append(copy)
    elif target is None:
        enemy.damage(-card.defense)
    else:
        target.attack = max(0, target.attack + card.attack)
        if card.kind == "itemGreen":
            target.defense += card.defense
            target.abilities += "".join(a for a in card.abilities if a not in target.abilities)
        else:
            target.abilities = "".join(a for a in target.abilities if a not in card.abilities)
            target.damage(-card.defense)
            if target.defense <= 0:
                for row in enemy.lanes:
                    if target in row:
                        row.remove(target)
                        break
    player.extra += card.draw
    player.damage(-card.health)
    enemy.damage(-card.enemy_health)


def _attack(player: _Player, enemy: _Player, lane: int, attacker: _Copy) -> None:
    attacker.attacked = True
    defenders = enemy.lanes[lane]
    guard = next((c for c in defenders if "G" in c.abilities), None)
    if guard is None:
        dealt = attacker.attack
        enemy.damage(dealt)
    else:
        defense = guard.defense
        dealt = guard.damage(attacker.attack, "L" in attacker.abilities)
        attacker.damage(guard.attack, "L" in guard.abilities)
        if "B" in attacker.abilities and dealt > defense:
            enemy.damage(dealt - defense)
        if guard.defense <= 0:
            defenders.remove(guard)
        if attacker.defense <= 0:
            player.lanes[lane].remove(attacker)
    if "D" in attacker.abilities:
        player.health += dealt


def _max_attack(player: _Player, enemy: _Player) -> bool:
    for i, lane in enumerate(player.lanes):
        attackers = (c for c in lane if not c.attacked and (c.ready or "C" in c.abilities))
        best = max(attackers, key=attrgetter("attack"), default=None)
        if best is not None:
            _attack(player, enemy, i, best)
            return True
    lane_index = next((i for i, lane in enumerate(player.lanes) if len(lane) < 3), None)
    if lane_index is not None:
        choices = (c for c in player.hand if c.card.kind == "creature" and c.card.cost <= player.mana)
        best = max(choices, key=attrgetter("attack"), default=None)
        if best is not None:
            _play(player, enemy, best, lane=lane_index)
            return True
    return False


def _rule_based(player: _Player, enemy: _Player, turn: int) -> bool:
    lane_index = turn % 2
    for copy in player.hand:
        if copy.card.cost > player.mana:
            continue
        kind = copy.card.kind
        if kind == "creature" and len(player.lanes[lane_index]) < 3:
            _play(player, enemy, copy, lane=lane_index)
        elif kind == "itemGreen" and (friends := player.lanes[0] or player.lanes[1]):
            _play(player, enemy, copy, friends[0])
        elif kind == "itemRed" and (foes := enemy.lanes[0] or enemy.lanes[1]):
            _play(player, enemy, copy, foes[0])
        elif kind == "itemBlue":
            _play(player, enemy, copy)
        else:
            continue
        return True
    for i, lane in enumerate(player.lanes):
        for creature in lane:
            # The reference rule-based agent skips newly summoned Charge creatures.
            if creature.ready and not creature.attacked:
                _attack(player, enemy, i, creature)
                return True
    return False


def _battle(cards: Cards, deck_a: Deck, deck_b: Deck, first: int) -> tuple[int, int, int, int]:
    """Play in draw order. Winner and healths refer to deck A (0) and B (1), independent of seat."""
    if first not in (0, 1):
        raise ValueError("first must be 0 or 1")
    players = (_deal(cards, deck_a, first), _deal(cards, deck_b, 1 - first))
    turn = 1
    while True:
        for index in (first, 1 - first):
            player, enemy = players[index], players[1 - index]
            player.start(turn)
            while player.health > 0 and enemy.health > 0:
                acted = _max_attack(player, enemy) if player.style == "fast" else _rule_based(player, enemy, turn)
                if not acted:
                    break
            if player.health <= 0 or enemy.health <= 0:
                # D-48 checks the first seat's death first, including simultaneous lethal.
                winner = 1 - first if players[first].health <= 0 else first
                return winner, turn, players[0].health, players[1].health
        turn += 1


def play_match(cards: Cards, deck_a: Deck, deck_b: Deck, first: int, match_seed: int) -> tuple[int, int]:
    """Shuffle copies in stored order and return the winning deck index and one-based round."""
    stream = Stream(match_key(match_seed))
    a, b = list(deck_a), list(deck_b)
    stream.shuffle(a)
    stream.shuffle(b)
    winner, turns, _, _ = _battle(cards, a, b, first)
    return winner, turns


@dataclass(frozen=True)
class Pairing:
    deck_a: Deck
    deck_b: Deck
    first: int
    match_seed: int


def _play_pairing(cards: Cards, pair: Pairing) -> tuple[int, int]:
    return play_match(cards, pair.deck_a, pair.deck_b, pair.first, pair.match_seed)


def play_matches(cards: Cards, pairings: Sequence[Pairing], workers: int | None = None) -> list[tuple[int, int]]:
    """Return integer winners and rounds in input order, regardless of worker completion order."""
    count = (os.cpu_count() or 1) if workers is None else workers
    if count < 1:
        raise ValueError("workers must be positive")
    if not pairings:
        return []
    chunk = (len(pairings) + count - 1) // count
    with ProcessPoolExecutor(max_workers=count, mp_context=get_context("spawn")) as pool:
        return list(pool.map(_play_pairing, repeat(cards), pairings, chunksize=chunk))


def count_wins(pairings: Sequence[Pairing], results: Sequence[tuple[int, int]]) -> Counter[tuple[int, ...]]:
    """Count each win against the stored deck, independently of which seat played first."""
    wins: Counter[tuple[int, ...]] = Counter()
    for pair, (winner, _) in zip(pairings, results, strict=True):
        deck = (pair.deck_a, pair.deck_b)[winner]
        wins[tuple(deck)] += 1
    return wins
