"""Step 1, independent LOCM battle and candidate tests (R-M0-03)."""

from collections import deque
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

import pytest

from sporo0 import sim
from sporo0.body import PlanError, plan
from sporo0.config import Values, load_baseline, load_setup

CARDS = sim.PUBLISHED


def test_sim_plan():
    """AC-M0-02: all creature triples change, items and the published list stay intact."""
    setup = load_setup(Path("examples/cardgame.toml"))
    genes = load_baseline(Path(setup.thrive.baseline), setup.seed.genes)
    assert plan(CARDS, genes=genes) == CARDS
    tuned = plan(CARDS, (Values(0, 12, 12),) * 116)
    assert tuned[:116] == tuple(replace(c, cost=0, attack=12, defense=12) for c in CARDS[:116])
    assert tuned[116:] == CARDS[116:]
    assert CARDS[0].cost == 1
    with pytest.raises(PlanError, match="116 creature triples"):
        plan(CARDS, genes[:-1])


def test_sim_same_seed_same_win_rates(fast, slow, combo):
    """AC-M0-01: replay two sets of match seeds and distinguish their win rates."""

    def rates(start):
        return tuple(
            sum(sim.play_match(CARDS, a, b, i % 2, start + i)[0] == 0 for i in range(64)) / 64
            for a, b in ((fast, slow), (slow, combo), (combo, fast))
        )

    first, second = rates(0), rates(64)
    assert first == rates(0)
    assert second == rates(64)
    assert first != second


def test_sim_strong_card(fast):
    """AC-M0-02: pair 512 seeds (0..511) and alternating seats, requiring a gain over 20 points.

    Under independent seeds and no expected gain, paired win differences lie in [-1,1].
    Hoeffding bounds the chance of a gain over 0.20 by exp(-512*0.20**2/2) < 0.000036.
    """
    holder = (83, *fast[1:15]) * 2
    tuned = plan(
        CARDS, tuple(Values(0, 12, 12) if c.id == 83 else Values(c.cost, c.attack, c.defense) for c in CARDS[:116])
    )

    def matches(cards):
        return [sim.play_match(cards, holder, fast, i % 2, i) for i in range(512)]

    base, strong = matches(CARDS), matches(tuned)
    assert base == matches(CARDS)
    assert strong == matches(tuned)
    gain = sum((b[0] == 0) - (a[0] == 0) for a, b in zip(base, strong, strict=True))
    assert gain / 512 > 0.20


def test_sim_styles(fast, slow, combo):
    """AC-M0-01: published deck composition determines the bot, including for hand-built decks."""
    assert [sim.play_style(d) for d in (fast, slow, combo)] == ["fast", "slow", "combo"]
    for invalid in (fast[:-1], (1,) * 30, (*fast[:-1], 161), tuple(range(1, 31))):
        with pytest.raises(ValueError):
            sim.play_style(invalid)


def test_sim_shuffle_order():
    """AC-M0-21: actual opening and turn draws follow A/B stream order in either seat."""
    a, b = list(range(1, 31)), list(range(1, 31))
    draw = sim._Player.draw

    def run(first):
        seen = {"fast": [], "slow": []}

        def record(player, count):
            before = len(player.hand)
            draw(player, count)
            seen[player.style].extend(copy.card.id for copy in player.hand[before:])

        # IDs 1..30 have no published style. Assign A and B bots only for this vector.
        with patch.object(sim._Player, "draw", record), patch.object(sim, "play_style", side_effect=("fast", "slow")):
            result = sim.play_match(CARDS, a, b, first, 42)
        assert seen["fast"][:6] == [19, 9, 24, 16, 25, 14]
        assert seen["slow"][:6] == [21, 10, 9, 30, 18, 24]
        return result

    for first in (0, 1):
        assert run(first) == run(first)
    assert a == b == list(range(1, 31))


def test_sim_boolean_card_id(fast):
    """AC-M0-01: True cannot substitute for card 1 in a valid fast deck."""
    assert sim.play_style((1, *fast[1:])) == "fast"
    with pytest.raises(ValueError, match="published ids"):
        sim.play_match(CARDS, (True, *fast[1:]), fast, 0, 42)


def test_sim_simultaneous_lethal(simultaneous):
    """AC-M0-18: card 25 kills both players, awarding the second seat the match."""
    a, b = simultaneous
    assert sim._battle(CARDS, a, b, 0) == (1, 5, 0, -1)
    assert sim._battle(CARDS, b, a, 1) == (0, 5, -1, 0)


def test_sim_draws_and_mana(fast):
    """AC-M0-18: opening hands, full hand, bonus mana, runes, exhaustion and round 51."""
    a, b = sim._deal(CARDS, fast, 0), sim._deal(CARDS, fast, 1)
    assert (len(a.hand), len(b.hand)) == (4, 5)
    a.start(1)
    b.start(1)
    assert (len(a.hand), len(b.hand), a.mana, b.mana) == (5, 6, 1, 2)
    b.start(2)
    assert b.mana == 3
    b.mana = 0
    b.start(3)
    assert b.mana == 3
    a.damage(11)
    a.damage(-11)
    assert (a.rune, a.extra) == (15, 2)
    a.start(2)
    assert len(a.hand) == 8
    a.start(50)
    assert len(a.deck) == 22 and a.mana == 12
    a.start(51)
    assert not a.deck and (a.health, a.rune, a.extra) == (15, 10, 0)
    a.draw(3)
    assert a.health == 0


def test_sim_bot_order(fast, combo):
    """AC-M0-18: equal attacks keep hand order, and Charge differs between bots."""
    a, b = sim._deal(CARDS, fast, 0), sim._deal(CARDS, combo, 1)
    a.hand = [sim._Copy(CARDS[i - 1], i) for i in (3, 1)]
    a.start(1)
    assert sim._max_attack(a, b) and a.lanes[0][0].card.id == 3
    b.start(1)
    assert sim._rule_based(b, a, 1) and b.lanes[1][0].card.id == 83
    b.hand.clear()
    assert not sim._rule_based(b, a, 1)
    assert sim._max_attack(b, a) and a.health == 29


def test_sim_combat():
    """AC-M0-18: Ward, Lethal, Guard, Drain, Breakthrough, retaliation and blue creature damage."""
    player, enemy = sim._Player("fast", deque(), 0), sim._Player("slow", deque(), 1)
    attacker, guard = sim._Copy(CARDS[75], 1), sim._Copy(CARDS[63], 2)
    player.lanes[0].append(attacker)
    enemy.lanes[0].append(guard)
    assert guard.damage(0, True) == 0 and "W" in guard.abilities
    sim._attack(player, enemy, 0, attacker)
    assert "W" not in guard.abilities and guard.defense == 1 and attacker.defense == 4
    assert player.health == enemy.health == 30
    attacker.attacked = False
    sim._attack(player, enemy, 0, attacker)
    assert player.health == 35 and enemy.health == 26 and not enemy.lanes[0]
    blue = sim._Copy(CARDS[154], 3)
    enemy.hand.append(blue)
    enemy.mana = 3
    sim._play(enemy, player, blue, attacker)
    assert not player.lanes[0] and player.health == 34
    victim = sim._Copy(CARDS[61], 4)
    assert victim.defense == 12
    assert victim.damage(1, True) == 1 and victim.defense <= 0
