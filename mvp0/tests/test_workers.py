"""Step 1, match-level parallelism (R-M0-13)."""

import pytest

from sporo0 import sim


def test_sim_worker_order(fast, slow, combo, monkeypatch):
    """AC-M0-17: 1 and 4 workers reproduce ordered matches and integer wins."""
    decks = (fast, slow, combo)
    pairs = [sim.Pairing(decks[i % 3], decks[(i + 1) % 3], i % 2, 42 + i) for i in range(13)]

    def run(n):
        return sim.play_matches(sim.PUBLISHED, pairs, n)

    results = run(1)
    assert results == run(1) == run(4) == run(4)
    assert results == [sim.play_match(sim.PUBLISHED, p.deck_a, p.deck_b, p.first, p.match_seed) for p in pairs]
    assert len(set(results)) > 1
    wins = sim.count_wins(pairs, results)
    assert wins.total() == len(pairs)
    assert all(type(wins[deck]) is int for deck in decks)
    assert sim.count_wins(pairs[:2], [(1, 2), (0, 4)]) == {slow: 2}
    with pytest.raises(ValueError):
        sim.count_wins(pairs, results[:-1])
    monkeypatch.setattr(sim.os, "cpu_count", lambda: 2)
    assert results == run(None) == run(None)
    assert sim.play_matches(sim.PUBLISHED, [], 4) == []
    with pytest.raises(ValueError):
        run(0)
