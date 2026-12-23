"""The economy's goals, gate and order check on small tables (R-M1-06, RFC 0002 §10)."""

import measures
import pytest


def case(name, total, times, kind="clicker"):
    return {
        "case": name,
        "input": {},
        "units": [{"id": name, "tags": {"player_type": kind}}],
        "result": {"open": total, "unlocks": times + [None] * (19 - len(times))},
    }


def row(unlocked, kind="clicker", longest=0):
    record = {"longest_wait": longest, "unlocked": unlocked, "missed": 19 - unlocked}
    return {"unit": "u", "tags": {"player_type": kind}, "record": record}


def test_summary_counts_start_and_end():
    cases = [case("c", 1000, [900, 400]), case("a", 1000, [100, 200]), case("b", 3, [])]
    assert measures.summarize(cases) == [
        {"unit": "a", "record": {"longest_wait": 800, "unlocked": 2, "missed": 17}},
        {"unit": "b", "record": {"longest_wait": 1000, "unlocked": 0, "missed": 19}},
        {"unit": "c", "record": {"longest_wait": 500, "unlocked": 2, "missed": 17}},
    ]
    assert measures.summarize([]) == []


def test_means():
    rows = [row(19, longest=100), row(16, longest=301)]
    assert measures.longest_wait_share(rows) == 200.5
    assert measures.unlocks_missed(rows) == 1.5


def test_gate_takes_the_lowest_type_present():
    rows = [row(5), row(4), row(19, "idler"), row(5, "idler"), row(5, "idler"), row(0, "idler")]
    assert measures.lowest_type_share(rows) == 0.5
    assert measures.lowest_type_share(rows[2:]) == 0.75
    assert measures.lowest_type_share(rows[:1]) == 1


@pytest.mark.parametrize("name", ["longest_wait_share", "unlocks_missed", "lowest_type_share"])
def test_no_players_is_an_error(name):
    with pytest.raises(ValueError, match="at least one player"):
        getattr(measures, name)([])


def test_changes_count_genes_away_from_published():
    tuned = {"workers": {"1": {"cost_step": 10, "rate_step": 9}}, "research": {"2": {"price_step": 0}}}
    assert measures.changes_from_published(tuned, {}) == 2
    assert measures.changes_from_published({}, {}) == 0


def test_tiers_must_rise_in_cost():
    """Worker 7 costs 30M and worker 8 costs 125M, also when the file leaves one of them out."""
    assert measures.in_tier_order({}, {}, {}) == {"pass": True, "reason": ""}
    assert measures.in_tier_order({"workers": {"7": {"cost_step": 20}}}, {}, {})["pass"]
    both = {"workers": {"7": {"cost_step": 20}, "8": {"cost_step": 9}}}
    assert measures.in_tier_order(both, {}, {}) == {"pass": False, "reason": "workers tier 8 costs no more than tier 7"}
    # Research 10 and 11 cost 24G and 90G.
    assert not measures.in_tier_order({"research": {"11": {"price_step": 0}}}, {}, {})["pass"]


@pytest.mark.parametrize(
    ("tuned", "name"),
    [
        ({"workers": {"9": {"cost_step": 10}}}, "workers tier 9"),
        ({"workers": {"0": {}}}, "workers tier 0"),
        ({"research": {"1": {}, "12": {"price_step": 10}}}, "research tier 12"),
        ({"research": {"01": {}}}, "research tier 01"),
        ({"worker": {"1": {"cost_step": 10}}}, "table worker"),
        ({"research": {"3": {"cost_step": 10}}}, "research tier 3 gene cost_step"),
    ],
)
def test_names_the_simulator_ignores_fail_the_check(tuned, name):
    assert measures.in_tier_order(tuned, {}, {}) == {"pass": False, "reason": f"unknown {name}"}


def test_equal_costs_do_not_rise(monkeypatch):
    monkeypatch.setattr(measures, "start_values", lambda tuned, table, field: [1] * 11)
    assert not measures.in_tier_order({}, {}, {})["pass"]
