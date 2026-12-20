"""Step 1, fixed-order battles against gym-locm 2.0.0b1 (R-M0-15, D-48)."""

from dataclasses import replace
from unittest.mock import patch

import pytest

from sporo0 import sim

pytest.importorskip("gym_locm")
from gym_locm import agents, engine
from gym_locm.engine.phases import DraftPhase


class _DrawOrder:
    def shuffle(self, deck):
        pass


def _state(cards, decks):
    # The reference wheel lacks the draft card file. Battle preparation assigns its own instance ids.
    with patch.object(DraftPhase, "prepare", return_value=None):
        state = engine.State(seed=0, version="1.2")
    kinds = (engine.Creature, engine.GreenItem, engine.RedItem, engine.BlueItem)
    for player, deck in zip(state.players, decks, strict=True):
        player.deck = []
        for number in deck:
            c = cards[number - 1]
            kind = ("creature", "itemGreen", "itemRed", "itemBlue").index(c.kind)
            player.deck.append(
                kinds[kind](
                    c.id,
                    c.name,
                    kind,
                    c.cost,
                    c.attack,
                    c.defense,
                    c.abilities,
                    c.health,
                    c.enemy_health,
                    c.draw,
                    engine.Area.NONE,
                    "",
                )
            )
    state.phase = engine.Phase.BATTLE
    state._phase = state.battle_phase
    state.battle_phase.rng = _DrawOrder()
    state.battle_phase.prepare()
    return state


def _act(state, action, effects):
    player, enemy = state.current_player, state.opposing_player
    if action.type in (engine.ActionType.SUMMON, engine.ActionType.PASS):
        state.act(action)
        return
    origin, _ = state.battle_phase._find_card(action.origin)
    target = state.battle_phase._find_card(action.target)[0] if isinstance(action.target, int) else action.target
    before = player.health, enemy.health
    if target:
        stats = (target.attack, target.defense, target.keywords.copy())
    if action.type == engine.ActionType.ATTACK:
        charge = not origin.can_attack and "C" in origin.keywords
        state.act(action)
        if charge and origin.has_attacked_this_turn:
            effects.add("C")
        if "D" in origin.keywords and player.health > before[0]:
            effects.add("D")
        if target:
            if "G" in stats[2]:
                effects.add("G")
            if "W" in stats[2] and "W" not in target.keywords and target.defense == stats[1]:
                effects.add("W")
            if "L" in origin.keywords and target.is_dead and target.defense > 0:
                effects.add("L")
            if "B" in origin.keywords and enemy.health < before[1]:
                effects.add("B")
    else:
        state.act(action)
        if target and stats != (target.attack, target.defense, target.keywords):
            effects.add("green" if isinstance(origin, engine.GreenItem) else "red")
        if isinstance(origin, engine.BlueItem) and before != (player.health, enemy.health):
            effects.add("blue")


def _reference(cards, a, b, first):
    decks = (a, b) if first == 0 else (b, a)
    state = _state(cards, decks)
    bots = [
        agents.MaxAttackBattleAgent() if sim.play_style(d) == "fast" else agents.RuleBasedBattleAgent() for d in decks
    ]
    effects = set()
    for _ in range(2000):
        seat = int(state.current_player.id)
        action = bots[seat].act(state)
        _act(state, action, effects)
        if state.winner is not None:
            health = [p.health for p in state.players]
            return (int(state.winner) ^ first, state.turn, health[first], health[1 - first]), effects
    pytest.fail("reference battle failed to finish")


def test_sim_parity(fast, slow, combo, simultaneous):
    """AC-M0-18: all six abilities and item colours take effect in fixed battles, including reversed seats."""
    heavy = (69, 9, 10, 11, 12, 70, 72, 75, 85, 86, 97, 98, 99, 100, 40) * 2
    guards = (93, 64, 63, 55, 49, 94, 95, 96, 97, 98, 99, 100, 40, 7, 8) * 2
    lethal = (48, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 38, 39, 41, 84) * 2
    charge = (83, *fast[1:15]) * 2
    cases = [
        (fast, slow),
        (slow, combo),
        (combo, fast),
        (heavy, guards),
        (lethal, (94, *guards[1:5], 93, *guards[6:15]) * 2),
        (charge, fast),
        simultaneous,
    ]
    effects = set()
    for a, b in cases:
        for first in (0, 1):
            expected, seen = _reference(sim.PUBLISHED, a, b, first)
            assert (expected, seen) == _reference(sim.PUBLISHED, a, b, first)
            assert sim._battle(sim.PUBLISHED, a, b, first) == expected
            effects.update(seen)
    assert effects == set("BCDGLW") | {"red", "blue", "green"}


def test_sim_parity_exhaustion():
    """AC-M0-18: no damaging attacks, exhaustion starts in round 51 even with a full hand."""
    deck = (3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 47, 55, 63, 64, 65) * 2
    cards = tuple(replace(c, cost=12, attack=0, defense=12) if c.kind == "creature" else c for c in sim.PUBLISHED)
    for first in (0, 1):
        result = _reference(cards, deck, deck, first)
        assert result == _reference(cards, deck, deck, first)
        assert result[0] == sim._battle(cards, deck, deck, first) == ((1, 56, 0, 5) if first == 0 else (0, 56, 5, 0))


def test_sim_parity_opening(fast):
    """AC-M0-18: opening draws, second seat's bonus and stable equal-attack choices."""
    deck = (3, 1, *fast[4:15], 39, 40) * 2

    def opening():
        state = _state(sim.PUBLISHED, (deck, fast))
        bot = agents.MaxAttackBattleAgent()
        assert [c.id for c in state.current_player.hand] == list(deck[:5])
        state.act(bot.act(state))
        chosen = state.current_player.lanes[0][0].id
        state.act(engine.Action(engine.ActionType.PASS))
        return chosen, state.current_player.mana, [c.id for c in state.current_player.hand]

    assert opening() == opening() == (3, 2, list(fast[:6]))
    assert _reference(sim.PUBLISHED, deck, fast, 0) == _reference(sim.PUBLISHED, deck, fast, 0)
    assert sim._battle(sim.PUBLISHED, deck, fast, 0) == _reference(sim.PUBLISHED, deck, fast, 0)[0]
