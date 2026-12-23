"""The player sets (R-M1-06, AC-M1-29). No test draws a real promotion set (INV-2)."""

import json
from collections import Counter

import generate
import pytest

TEST_ONLY_SEED = 0x7E57_0000_0000_0001


def ids(rows):
    return {row["case"] for row in rows}


def test_traits_split_and_ids():
    rows = generate.players("train", 1, 100)
    assert rows == generate.players("train", 1, 100)
    assert Counter(row["input"]["type"] for row in rows) == {"clicker": 100, "idler": 100, "planner": 100}
    assert len(ids(rows)) == 300
    for row in rows:
        player = row["input"]
        assert row["split"] == "train"
        assert row["units"] == [{"id": row["case"], "tags": {"player_type": player["type"]}}]
        for trait, (low, high) in generate.TRAITS[player["type"]].items():
            assert type(player[trait]) is int and low <= player[trait] <= high
    assert {row["input"]["minutes"] for row in rows[:100]} >= {20, 40}


def test_each_set_has_its_own_stream():
    """The same seed still gives other players, and only the promotion set is marked so."""
    sets = {name: generate.players(name, 1, 100) for name in ("train", "tuning", "scratch")}
    assert len(set.union(*map(ids, sets.values()))) == 900
    assert not ids(sets["train"]) & ids(generate.players("train", 2, 100))
    assert {row["split"] for rows in sets.values() for row in rows} == {"train"}


def test_promotion_branch_with_three_players():
    rows = generate.players("promotion", TEST_ONLY_SEED, 1)
    assert [row["input"]["type"] for row in rows] == ["clicker", "idler", "planner"]
    assert {row["split"] for row in rows} == {"promotion"}
    assert not ids(rows) & ids(generate.players("train", TEST_ONLY_SEED, 1))


def test_command_writes_canonical_lines(tmp_path):
    generate.main(["tuning", "--seed", "3"], tmp_path)
    first = (tmp_path / "tuning.jsonl").read_bytes()
    generate.main(["tuning", "--seed", "3"], tmp_path)
    assert (tmp_path / "tuning.jsonl").read_bytes() == first
    assert [json.loads(line) for line in first.splitlines()] == generate.players("tuning", 3, 300)
    assert {name: counts[0] for name, counts in generate.PER_TYPE.items()} == {
        "train": 1000,
        "tuning": 300,
        "scratch": 1000,
        "promotion": 1000,
    }


@pytest.mark.parametrize(
    "arguments",
    [
        ["train"],
        ["promotion"],
        ["train", "--seed", "-1"],
        ["train", "--seed", str(1 << 64)],
        ["train", "--seed", "1", "--per-type", "0"],
        ["promotion", "--seed", str(TEST_ONLY_SEED), "--per-type", "1"],
        ["other", "--seed", "1"],
    ],
)
def test_command_refuses(arguments, tmp_path):
    with pytest.raises(SystemExit) as stopped:
        generate.main(arguments, tmp_path)
    assert stopped.value.code == 2 and not list(tmp_path.iterdir())
