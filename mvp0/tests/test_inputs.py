"""Fixed input generation and isolation (D-49, R-LANG-04)."""

import subprocess
import sys
from collections import Counter
from hashlib import sha256
from itertools import combinations
from pathlib import Path
from shutil import copytree

import pytest

from sporo0.config import load_setup
from sporo0.generate import generate
from sporo0.inputs import TRAIN_SET_HASH, hash_inputs, load_train
from sporo0.promotion import load_promotion
from sporo0.sim import play_style

DATA = Path(__file__).resolve().parents[1] / "data"


def files(directory):
    return tuple((directory / file).read_bytes() for file in ("decks.toml", "pairings.toml"))


def test_ac_m0_04_regenerate(tmp_path):
    """AC-M0-04: regeneration reproduces the committed files and the pinned seed-1 identity."""
    for seed in ("11", "29"):
        directory = tmp_path / seed
        directory.mkdir()
        subprocess.run(
            [sys.executable, "-c", "from sporo0.cli import main; raise SystemExit(main())", "inputs"],
            cwd=directory,
            env={"PYTHONHASHSEED": seed, "PYTHONPATH": str(DATA.parent)},
            check=True,
            timeout=120,
        )
        for name in ("train", "promotion"):
            assert files(directory / "data" / name) == files(DATA / name)
        assert hash_inputs(files(directory / "data/train")) == TRAIN_SET_HASH


def test_changed_seed():
    original = load_train(DATA / "train")
    changed = generate("train", 3)
    assert changed == generate("train", 3)
    assert [d.cards for d in changed.decks] != [d.cards for d in original.decks]
    assert [p.match_seed for p in changed.pairings] != [p.match_seed for p in original.pairings]


def test_promotion_case_alias():
    alias = DATA / "Promotion"
    if not alias.exists() or not alias.samefile(DATA / "promotion"):
        pytest.skip("case-sensitive filesystem")
    with pytest.raises(PermissionError, match="promotion"):
        load_train(alias)


@pytest.mark.parametrize("field", ["id", "deck_a", "deck_b", "first"])
def test_float_indices(tmp_path, field):
    directory = copytree(DATA / "train", tmp_path / "train")
    path = directory / ("decks.toml" if field == "id" else "pairings.toml")
    value = 1 if field == "deck_b" else 0
    line = f"{field} = {value}"
    text = path.read_text()
    assert line in text
    path.write_text(text.replace(line, line + ".0", 1))
    with pytest.raises(ValueError, match="invalid input records"):
        load_train(directory)


def test_ac_m0_05_train_refuses_promotion(tmp_path):
    alias = tmp_path / "alias"
    alias.symlink_to(DATA / "promotion")
    (tmp_path / "decks.toml").symlink_to(alias / "decks.toml")
    for path in (DATA / "promotion", alias, tmp_path):
        with pytest.raises(PermissionError, match="promotion"):
            load_train(path)


def test_ac_m0_15_disjoint_inputs():
    """AC-M0-15: committed sets are disjoint. test_ac_m0_15_spliced_train covers deck and match_seed at load time."""

    def identity(inputs):
        decks = [d.cards for d in inputs.decks]
        return (
            set(decks),
            {frozenset((decks[p.deck_a], decks[p.deck_b])) for p in inputs.pairings},
            {p.match_seed for p in inputs.pairings},
        )

    train = identity(load_train(DATA / "train"))
    promotion = identity(load_promotion(DATA / "promotion"))
    for a, b in zip(train, promotion, strict=True):
        assert a.isdisjoint(b)


@pytest.mark.parametrize(
    "loader,name,n,k,total,count",
    [(load_train, "train", 30, 8, 3480, 435), (load_promotion, "promotion", 60, 6, 10620, 1770)],
)
def test_schedule_and_styles(loader, name, n, k, total, count):
    inputs = loader(DATA / name)
    assert len(inputs.decks) == n
    assert Counter(d.style for d in inputs.decks) == dict.fromkeys(("combo", "fast", "slow"), n // 3)
    for i, d in enumerate(inputs.decks):
        assert d.id == i and d.style == play_style(d.cards)
        assert tuple(sorted(d.cards)) == d.cards
    assert len(inputs.pairings) == len({p.match_seed for p in inputs.pairings}) == total
    assert total // k == count
    for index, (a, b) in enumerate(combinations(range(n), 2)):
        group = inputs.pairings[index * k : (index + 1) * k]
        assert [(p.deck_a, p.deck_b, p.first) for p in group] == [(a, b, r % 2) for r in range(k)]
    digest = sha256()
    for data in files(DATA / name):
        digest.update(len(data).to_bytes(8, "big"))
        digest.update(data)
    assert inputs.set_hash == digest.hexdigest()


@pytest.mark.parametrize("problem", ["blank", "header", "style", "deck", "seed", "seat", "order"])
def test_invalid_inputs(tmp_path, problem):
    directory = copytree(DATA / "train", tmp_path / "train")
    deck = problem in ("blank", "style", "deck", "order")
    path = directory / ("decks.toml" if deck else "pairings.toml")
    lines = path.read_text().splitlines()
    if problem == "blank":
        lines.append("")
    elif problem == "header":
        lines[2] = 'set_seed = "2"'
    elif problem == "style":
        lines[6] = 'style = "fast"'
    elif problem == "deck":
        lines[12] = lines[7]
    elif problem == "seed":
        lines[14] = lines[8]
    elif problem == "seat":
        lines[7] = "first = 1"
    else:
        lines[6], lines[7] = lines[7], lines[6]
    path.write_text("\n".join(lines) + "\n")
    with pytest.raises(ValueError):
        load_train(directory)


def test_matches_per_season(tmp_path):
    path = tmp_path / "setup.toml"
    path.write_text(Path("examples/cardgame.toml").read_text().replace("3480", "3481"))
    with pytest.raises(ValueError, match=r"habitat\.matches_per_season"):
        load_setup(path)
