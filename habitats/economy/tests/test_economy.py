"""The economy's rules, by hand and against the second-by-second reference (R-M1-06, RFC 0002 §10)."""

import json
import subprocess
import sys
import tomllib
from concurrent.futures import ProcessPoolExecutor
from hashlib import sha256
from pathlib import Path

import economy
import generate
import pytest
import reference
from published import GENES, PUBLISHED, STEPS, start_values
from sporo_sim import Rng, canonical_json

HERE = Path(__file__).resolve().parents[1]
CLICKER = {"type": "clicker", "minutes": 20, "interval": 0, "clicks": 30}
IDLER = {"type": "idler", "minutes": 120, "interval": 20, "clicks": 10}
PLANNER = {"type": "planner", "minutes": 60, "interval": 0, "clicks": 40}


@pytest.fixture
def after(monkeypatch):
    """The state after the given open seconds, one number a day."""

    def run(player, *days, tuned=None):
        monkeypatch.setattr(economy, "open_seconds", lambda minutes, seed: list(days))
        return economy.play(tuned or {}, player, 1)

    return run


def test_published_table_hash_and_licence():
    """AC-M1-38: the table, the game's commit and its licence are the recorded ones."""
    digest = sha256((HERE / "numbers.json").read_bytes()).hexdigest()
    assert digest == "b839133eb3b74637f4f7f046e6380f0e64112627ee6cfd5c1d3917920b50a156"
    assert PUBLISHED["commit"] == "d6762d54eced10cca613262072fe5b44d157aa38"
    assert [len(PUBLISHED[t]) for t in ("workers", "research", "upgrades")] == [8, 11, 63]
    assert "Copyright (c) 2014-2016" in (HERE / "LICENSE-particle-clicker").read_text(encoding="utf-8")


def test_baseline_is_the_published_numbers():
    baseline = tomllib.loads((HERE.parents[1] / "examples/baseline_economy.toml").read_text(encoding="utf-8"))
    assert baseline == {
        table: {str(tier): dict.fromkeys(genes.values(), 10) for tier in range(1, len(PUBLISHED[table]) + 1)}
        for table, genes in GENES.items()
    }
    for table, genes in GENES.items():
        for field in genes:
            assert start_values(baseline, table, field) == [row[field] * 1000 for row in PUBLISHED[table]]


def test_start_value_steps_and_missing_tier():
    assert (len(STEPS), STEPS[0], STEPS[10], STEPS[20]) == (21, 250, 1000, 4000)
    costs = start_values({"workers": {"2": {"cost_step": 1, "rate_step": 10}}}, "workers", "cost")
    assert costs[:3] == [40_000, 600 * 287, 7_500_000]


def test_open_time_is_one_draw_a_day():
    rng = Rng(5)
    draws = [rng.below(41) for _ in range(2)]
    assert economy.open_seconds(30, 5) == [1800 * (80 + draw) // 100 for draw in draws]
    assert economy.open_seconds(30, 5) == economy.open_seconds(30, 5)
    assert all(16 * 60 <= day <= 24 * 60 for seed in range(50) for day in economy.open_seconds(20, seed))


def test_attended_time():
    """Attention starts again with each session, and a session can end within it."""
    assert list(economy.spells([1230, 40], 20)) == [(60, True), (1140, False), (30, True), (40, True)]
    assert list(economy.spells([1200, 100], 20)) == [(60, True), (1140, False), (60, True), (40, False)]
    assert list(economy.spells([1230, 40], 0)) == [(1230, True), (40, True)]


def test_first_seconds_by_hand(after):
    """30 clicks bring 30 data at second 10, which buys research at 10 and 18. Two reputation pay 10 money a second."""
    end = after(CLICKER, 9)
    assert (end["data"], end["levels"][0], end["unlocks"]) == (0, 0, [None] * 19)
    end = after(CLICKER, 10)
    assert (end["data"], end["money"], end["levels"][0], end["unlocks"][0]) == (2000, 0, 2, 10)
    end = after(CLICKER, 13)
    assert (end["money"], end["hired"][0]) == (30_000, 0)
    end = after(CLICKER, 14)
    assert (end["money"], end["hired"][0], end["unlocks"][11]) == (0, 1, 14)
    # One worker brings 6 data by second 20, the clicks 30. That pays 32 for research, and 60 money a second worker.
    end = after(CLICKER, 20)
    assert (end["data"], end["money"], end["levels"][0], end["hired"][0]) == (6000, 0, 3, 2)


def test_state_and_click_count_carry_over(after):
    whole, split = after(CLICKER, 400), after(CLICKER, 5, 95, 1, 299)
    assert split == whole and whole["unlocks"][1] is not None


def test_costs_floor_to_whole_units(after):
    """2.87 grows to floor(5.166) = 5, then 9, then 16, so 30 data buy three levels."""
    end = after(CLICKER, 10, tuned={"research": {"1": {"price_step": 1}}})
    assert (end["levels"][0], end["data"]) == (3, 30_000 - 2870 - 5000 - 9000)
    assert [economy.grown(cost, 1150) for cost in (100_000, 7_000, 2_870)] == [115_000, 8_000, 3_000]


def test_idler_earns_but_does_not_buy_while_away(after):
    left, back, bought = after(IDLER, 60), after(IDLER, 1200), after(IDLER, 1201)
    for table in ("levels", "hired", "used"):
        assert left[table] == back[table]
    # The last second attended decides the income of the next 1140.
    assert back["money"] - left["money"] == 1140 * 5 * left["levels"][0] * 1000
    assert back["data"] - left["data"] == 1140 * left["hired"][0] * 1000
    assert sum(bought["levels"]) > sum(back["levels"]) and sum(bought["hired"]) > sum(back["hired"])
    # A new session is attended from its start.
    assert sum(after(IDLER, 600, 1)["levels"]) > sum(after(IDLER, 601)["levels"])


def test_newest_item_first():
    costs = [5, 5, 5, 50]
    assert economy.newest({0: 1, 1: 9, 2: 3, 3: 10}, costs, 10) == 1
    assert economy.newest({2: 9, 0: 9, 1: 9}, costs, 10) == 2
    assert economy.newest({3: 1}, costs, 10) is None


def test_tie_between_items_seen_in_one_second(after):
    """Workers 1 and 2 cost 160 and 150. 40 money a second shows both at second 12 and pays for both at 14."""
    tuned = {
        "workers": {"1": {"cost_step": 20}, "2": {"cost_step": 0}},
        "research": {"1": {"reputation_step": 20}},
    }
    assert after(CLICKER, 14, tuned=tuned)["hired"][:2] == [0, 1]
    assert after(CLICKER, 18, tuned=tuned)["hired"][:2] == [1, 1]


def test_best_gain_per_cost():
    assert economy.best([(1, 40, 0), (8, 300, 1), (2, 100, 2)]) == 1
    assert economy.best([(2, 80, 0), (1, 40, 5), (1, 40, 3)]) == 3
    assert economy.best([(1, 40, 3), (1, 40, 5), (2, 80, 0)]) == 3
    assert economy.best([(0, 1, 0)]) is None
    assert economy.best([]) is None


def test_cheapest_research_upgrade_first():
    """Upgrade 63 costs less than upgrade 62, so it goes first although its position is higher."""
    offers = [(economy.UPGRADES[n - 1]["cost"], n) for n in (62, 63)]
    assert offers == [(1_000_000_000_000, 62), (400_000_000_000, 63)]
    for seen in (offers, offers[::-1]):
        assert economy.cheapest(seen, 399_999_999_999) is None
        assert economy.cheapest(seen, 400_000_000_000) == 63
        assert economy.cheapest(seen, 1_000_000_000_000) == 63
    assert economy.cheapest([(5, 4), (5, 2)], 5) == 2


def test_planner_waits_for_the_best_item(after):
    """The first upgrade on clicks adds 4 data a second for 200 money. The planner passes a worker for 135."""
    first_click = 33  # upgrade 34
    paid = next(n for n in range(1, 200) if after(PLANNER, n)["used"][first_click])
    waiting = after(PLANNER, paid - 1)
    assert waiting["hired"][0] == 3 and 135_000 <= waiting["money"] < 200_000
    assert after(PLANNER, paid)["hired"][0] == 3


def test_planner_buys_research_upgrades_at_once(after):
    """Upgrade 61 adds no data, so only its own rule buys it. It doubles the reputation of later research alone."""
    assert [i + 1 for i, alone in enumerate(economy.FOR_RESEARCH) if alone] == [61, 62, 63]
    low, high = 1, 3000
    while low < high:
        middle = (low + high) // 2
        low, high = (low, middle) if after(PLANNER, middle)["used"][60] else (middle + 1, high)
    before, now = after(PLANNER, low - 1), after(PLANNER, low)
    grant = 5 * sum(n * row["reputation"] for n, row in zip(before["levels"], PUBLISHED["research"], strict=True))
    assert before["used"][60] == 0 and before["levels"][0] >= 5
    assert before["money"] < 7_500_000 <= before["money"] + grant * 1000
    assert now["used"][60] == 1


@pytest.mark.parametrize("rate", [0, 1, 7])
@pytest.mark.parametrize("clicked", [0, 3, 40])
def test_seconds_to_matches_counting(rate, clicked):
    for phase in range(10):
        for need in range(1, 120):
            if not rate and not clicked:
                assert economy.seconds_to(need, rate, clicked, phase) == economy.NEVER
                continue
            have = second = 0
            while have < need:
                second += 1
                have += rate + clicked * ((phase + second) % 10 == 0)
            assert economy.seconds_to(need, rate, clicked, phase) == second
    assert economy.seconds_to(0, rate, clicked, 0) == 1


def random_genome(seed):
    rng = Rng(seed)
    return {
        table: {
            str(tier): {gene: rng.below(21) for gene in genes.values()} for tier in range(1, len(PUBLISHED[table]) + 1)
        }
        for table, genes in GENES.items()
    }


def both(job):
    tuned, player, seed = job
    return economy.play(tuned, player, seed), reference.play(tuned, player, seed)


def test_event_jumps_equal_every_second():
    """20 players of each type, each at the published numbers and at a random genome of its own. Whole states agree."""
    rows = generate.players("tuning", 99, 20)
    jobs = [
        (tuned, row["input"], int(row["seed"])) for i, row in enumerate(rows) for tuned in ({}, random_genome(1000 + i))
    ]
    with ProcessPoolExecutor(4) as pool:
        ends = list(pool.map(both, jobs))
    assert len(ends) == 120
    for (_, player, seed), (jumped, stepped) in zip(jobs, ends, strict=True):
        assert jumped == stepped, (player, seed)
        assert sum(jumped["levels"]) > 20
    assert any(end["used"][61] for end, _ in ends) and any(None in end["unlocks"] for end, _ in ends)


def test_adapter_returns_open_time_and_unlocks():
    """The process that the engine starts gives the reference's result for the loaded genome and seed."""
    tuned, player, seed = random_genome(3), PLANNER, 1 << 63
    digest = sha256(canonical_json(tuned)).hexdigest()
    case = {"case": "a", "input": player, "seed": str(seed)}
    messages = [
        {"op": "hello", "protocol": [1], "seq": 0},
        {"op": "load", "tuned": tuned, "tuned_hash": digest, "seq": 1},
        {"op": "simulate", "tuned_hash": digest, "cases": [case], "seq": 2},
    ]
    done = subprocess.run(
        [sys.executable, "-I", HERE / "run.py"],
        input=b"".join(canonical_json(message) + b"\n" for message in messages),
        capture_output=True,
        timeout=60,
        check=True,
    )
    hello, _, reply = (json.loads(line)["ok"] for line in done.stdout.splitlines())
    assert hello["checks"] == ["in_tier_order"] and len(hello["measures"]) == 4
    end = reference.play(tuned, player, seed)
    assert end["unlocks"][0] is not None
    assert reply["results"] == [{"open": end["open"], "unlocks": end["unlocks"]}]


def test_same_seed_same_bytes():
    """INV-1. The result holds only seconds, far below 2^53."""
    for player in (CLICKER, IDLER, PLANNER):
        first, second = (economy.play(random_genome(3), player, 1 << 63) for _ in range(2))
        assert canonical_json({k: first[k] for k in ("open", "unlocks")}) == canonical_json(
            {k: second[k] for k in ("open", "unlocks")}
        )
        assert first == second and json.dumps(first)
