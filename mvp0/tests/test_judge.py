"""Baseline, gates and per-set scoring (AC-M0-05..07, D-50)."""

import subprocess
import sys
import tomllib
from dataclasses import replace
from hashlib import sha256
from pathlib import Path
from shutil import copyfile

import pytest
import tomli_w

from sporo0 import judge, promotion, search, sim
from sporo0.body import PlanError
from sporo0.config import Measure, Must, Values, load_setup
from sporo0.inputs import STYLES, Deck, Inputs, Pairing, load_train
from sporo0.judge import Measures, Record, Result, Score

SETUP = Path("examples/cardgame.toml")
TRAIN = Path("data/train")
PROMOTION = Path("data/promotion")
DISTANCE = "distance_from_50pct_win_rate"


@pytest.fixture
def setup(tmp_path, monkeypatch):
    config = load_setup(SETUP)
    config = replace(config, thrive=replace(config.thrive, baseline=str(Path(config.thrive.baseline).resolve())))
    for directory in (TRAIN, PROMOTION):
        (tmp_path / directory).mkdir(parents=True)
        for name in ("decks.toml", "pairings.toml"):
            copyfile(directory / name, tmp_path / directory / name)
    monkeypatch.chdir(tmp_path)
    return config


def test_ac_m0_06_train_baseline(setup, monkeypatch, forbid_open):
    """AC-M0-05, AC-M0-06: cold and warm train work without promotion or any attempt to open it."""
    PROMOTION.rename("unavailable")
    forbid_open(PROMOTION)
    monkeypatch.setattr(promotion, "load_promotion", lambda path: pytest.fail("unexpected promotion load"))
    first = judge.train_baseline(setup, 1)
    (cache,) = (TRAIN / "baseline").glob("*.toml")
    raw = cache.read_bytes()
    cache.unlink()
    second = judge.train_baseline(setup, 2)
    assert first == second
    assert cache.read_bytes() == raw
    assert not (PROMOTION / "baseline").exists()
    assert first.result.measures.changes_from_current_cards == 0
    assert tuple(dict(first.result.distances)) == STYLES
    assert first.inputs == load_train(TRAIN)
    assert raw.endswith(b"\n") and not raw.endswith(b"\n\n") and b"\r" not in raw
    saved = tomllib.loads(raw.decode())
    assert saved["set_hash"] == first.inputs.set_hash
    assert saved["measures"][DISTANCE] == first.result.measures.distance_from_50pct_win_rate.hex()
    assert list(saved["distances"]) == list(STYLES)
    assert [r["id"] for r in saved["records"]] == list(range(30))
    monkeypatch.setattr(sim, "play_matches", _no_matches)
    warm = judge.train_baseline(setup)
    assert first == warm
    assert warm.evaluate(warm.genes) == warm.result
    for style in (None, *STYLES):
        assert warm.score(warm.result, style) == Score((1.0, 1.0, 1.0), 0.0)
    thrive = replace(setup.thrive, less=setup.thrive.less[::-1], more=())
    changed = judge.train_baseline(replace(setup, thrive=thrive))
    assert changed.score(changed.result) == Score((1.0, 1.0), 0.0)
    assert not PROMOTION.exists()


def _no_matches(*args):
    pytest.fail("unexpected simulation")


def test_ac_m0_06_promotion_baseline(setup, monkeypatch):
    """AC-M0-06, AC-M0-05: only the promotion loader supplies these matches and the cache is separate."""
    first = promotion.promotion_baseline(setup, 2)
    assert first.inputs == promotion.load_promotion(PROMOTION)
    assert first.result.distances == ()
    assert first.score(first.result) == Score((1.0, 1.0, 1.0), 0.0)
    assert not (TRAIN / "baseline").exists()
    (path,) = (PROMOTION / "baseline").glob("*.toml")
    raw = path.read_bytes()
    assert "distances" not in tomllib.loads(raw.decode())
    path.unlink()
    assert promotion.promotion_baseline(setup, 2) == first
    assert path.read_bytes() == raw
    monkeypatch.setattr(sim, "play_matches", _no_matches)
    assert promotion.promotion_baseline(setup) == first
    path.write_bytes(raw.replace(b'set = "promotion"', b'set = "train"'))
    with pytest.raises(ValueError, match="invalid baseline cache"):
        promotion.promotion_baseline(setup)


def test_judge_measures():
    """AC-M0-06: hand-counted gains, including decks at or below the pick threshold."""
    decks = (Record(2, 3, 4), Record(1, 2, 4), Record(0, 1, 4))
    assert judge.distance_from_50pct_win_rate(decks) == 0.5 / 3
    assert judge.decks_played(decks).hex() == "0x1.2984ecd441ab1p+0"
    assert judge.decks_played(decks[:1]) == 1.0
    assert judge.changes_from_current_cards((Values(2, 4, 2), Values(1, 1, 2)), (Values(1, 2, 5), Values(1, 0, 2))) == 7
    for measure in (judge.decks_played, judge.distance_from_50pct_win_rate):
        with pytest.raises(ValueError, match="at least one deck"):
            measure(())
        with pytest.raises(ValueError, match="positive matches"):
            measure((Record(0, 0, 0),))
    with pytest.raises(ValueError, match="pick weight"):
        judge.decks_played((Record(1, 2, 5),))
    with pytest.raises(ValueError, match="creature"):
        judge.changes_from_current_cards((), ())


def test_judge_normalization(setup):
    """AC-M0-06: weighted gains in less-then-more order with same-style denominators."""
    base = Result((), Measures(0.25, 0, 4.0), (("fast", 0.125),))
    result = Result((), Measures(0.125, 10, 6.0), (("fast", 0.25),))
    assert judge.score(setup.thrive, result, base) == Score((0.5, 1.25, 1.5), 5.75 / 13)
    assert judge.score(setup.thrive, result, base, "fast") == Score((2.0, 1.25, 1.5), -9.25 / 13)
    assert judge.score(setup.thrive, base, base, "fast") == Score((1.0, 1.0, 1.0), 0.0)


def test_judge_distance_scale(setup):
    """AC-M0-06: dynamic zero and nonzero baselines, including a style mismatch in either direction."""
    zero = Result((), Measures(0.0, 0, 3.0), (("slow", 0.0),))
    other = Result((), Measures(0.25, 0, 2.0), (("slow", 0.125),))
    scaled = replace(setup.thrive, less=(Measure(DISTANCE, 2, 1),), more=())
    assert judge.score(scaled, zero, zero) == Score((1.0,), 0.0)
    assert judge.score(scaled, other, zero, "slow") == Score((1.125,), -0.125)
    with pytest.raises(ValueError, match=r"less\[0\].*distance.*requires scale"):
        judge.score(setup.thrive, zero, zero)
    with pytest.raises(ValueError, match=r"less\[0\].*distance.*forbids scale"):
        judge.score(scaled, other, other)
    for a, b in ((zero, other), (other, zero)):
        mixed = replace(a, distances=b.distances)
        with pytest.raises(ValueError, match=r"less\[0\].*distance.*slow"):
            judge.score(setup.thrive, mixed, mixed, "slow")


@pytest.mark.parametrize("weight", [0, -1, 1.5, True])
def test_judge_weight(tmp_path, weight):
    """AC-M0-06: reject weights that are not positive integers at their setup line."""
    data = tomllib.loads(SETUP.read_text())
    data["thrive"]["more"][0]["weight"] = weight
    path = tmp_path / "setup.toml"
    path.write_text(tomli_w.dumps(data))
    with pytest.raises(ValueError, match=r"more\[0\].weight"):
        load_setup(path)


@pytest.mark.parametrize("gene", ["cost", "attack", "defense"])
def test_judge_published_baseline(tmp_path, monkeypatch, gene):
    """AC-M0-03, R-M0-05: formatting is free but an in-range edit fails before baseline simulation."""
    data = tomllib.loads(SETUP.read_text())
    original = Path(data["thrive"]["baseline"])
    baseline = tomllib.loads(original.read_text())
    path = tmp_path / "cards.toml"
    path.write_text("# equivalent baseline\n" + tomli_w.dumps(baseline))
    data["thrive"]["baseline"] = str(path)
    setup = tmp_path / "setup.toml"
    setup.write_text(tomli_w.dumps(data))
    assert judge.baseline_genes(load_setup(setup)) == judge.baseline_genes(load_setup(SETUP))
    baseline["creatures"]["1"][gene] += 1
    path.write_text(tomli_w.dumps(baseline))
    monkeypatch.setattr(search, "train_baseline", _no_matches)
    with pytest.raises(ValueError, match=rf"thrive\.baseline\.creatures\.1\.{gene}\b"):
        search.run_search(setup, 1, 1, 3)


@pytest.mark.parametrize(
    "weights, key",
    [
        ((10**309, 1, 2), r"less\[0\]"),
        ((10**308, 10**308, 2), r"less\[1\]"),
        ((10**308, 1, 10**308), r"more\[0\]"),
    ],
)
def test_judge_weight_overflow(tmp_path, monkeypatch, weights, key):
    """AC-M0-03, AC-M0-06, D-54: refuse the first overflowing weight at setup and in direct calls."""
    data = tomllib.loads(SETUP.read_text())
    for line, weight in zip(data["thrive"]["less"] + data["thrive"]["more"], weights, strict=True):
        line["weight"] = weight
    path = tmp_path / "setup.toml"
    path.write_text(tomli_w.dumps(data))
    monkeypatch.setattr(search, "train_baseline", _no_matches)
    message = rf"thrive\.{key}\.weight\b"
    with pytest.raises(ValueError, match=message):
        search.run_search(path, 1, 1, 3)
    thrive = load_setup(SETUP).thrive
    distance, changes = thrive.less
    direct = replace(
        thrive,
        less=(replace(distance, weight=weights[0]), replace(changes, weight=weights[1])),
        more=(replace(thrive.more[0], weight=weights[2]),),
    )
    base = Result((), Measures(0.25, 0, 4.0), ())
    with pytest.raises(ValueError, match=message):
        judge.score(direct, base, base)


def test_judge_empty_lines(tmp_path):
    """AC-M0-06: the weighted mean needs at least one line."""
    data = tomllib.loads(SETUP.read_text())
    data["thrive"]["less"] = data["thrive"]["more"] = []
    path = tmp_path / "setup.toml"
    path.write_text(tomli_w.dumps(data))
    with pytest.raises(ValueError, match="at least one"):
        load_setup(path)


def _tiny():
    decks = tuple(Deck(i, style, (1,)) for i, style in enumerate(STYLES))
    pairs = (Pairing(0, 1, 1, 17), Pairing(0, 2, 0, 31), Pairing(1, 2, 1, 49))
    return Inputs("train", 1, decks[::-1], pairs)


@pytest.fixture
def tiny(monkeypatch):
    inputs = _tiny()
    monkeypatch.setattr(judge, "load_train", lambda path: inputs)

    def play(cards, pairs, workers):
        assert pairs == [sim.Pairing((1,), (1,), p.first, p.match_seed) for p in inputs.pairings]
        return [(0, 1), (0, 1), (1, 1)]

    monkeypatch.setattr(sim, "play_matches", play)
    return inputs


def test_judge_deck_ids_and_seats(setup, tiny):
    """AC-M0-06: equal card tuples, stored match parameters, cross-style matches and a winless deck."""
    with pytest.raises(ValueError, match=r"less\[0\].*slow"):
        judge.train_baseline(setup)
    thrive = replace(setup.thrive, less=setup.thrive.less[1:])
    baseline = judge.train_baseline(replace(setup, thrive=thrive))
    assert baseline.result.records == (Record(0, 2, 2), Record(1, 0, 2), Record(2, 1, 2))
    assert baseline.result.distances == (("combo", 0.5), ("fast", 0.5), ("slow", 0.0))
    assert baseline.result.measures.distance_from_50pct_win_rate == 1 / 3
    with pytest.raises(ValueError, match=r"less\[0\].*slow"):
        judge.train_baseline(setup)


def test_ac_m0_07_gates_before_play(setup, tiny, monkeypatch):
    """AC-M0-07: one changed card passes even with three edits, two are dropped before simulation."""
    thrive = replace(setup.thrive, must=(Must("cards_changed_at_most", 1),), less=setup.thrive.less[1:])
    base = judge.train_baseline(replace(setup, thrive=thrive))
    genes = (Values(2, 3, 2), *base.genes[1:])
    accepted = base.evaluate(genes)
    assert accepted.measures.changes_from_current_cards == 3
    assert base.evaluate(genes) == accepted
    monkeypatch.setattr(sim, "play_matches", _no_matches)
    assert base.evaluate((genes[0], Values(12, 12, 12), *genes[2:])) is None
    impossible = replace(thrive, must=(Must("cards_changed_at_most", -1),))
    with pytest.raises(ValueError, match="baseline.*cards_changed_at_most"):
        judge.train_baseline(replace(setup, thrive=impossible))


@pytest.mark.parametrize("warm", [False, True])
def test_judge_baseline_plan_error(setup, tiny, monkeypatch, warm):
    """AC-M0-07, D-55: even cached baseline records cannot bypass planning."""
    setup = replace(setup, thrive=replace(setup.thrive, less=setup.thrive.less[1:]))
    if warm:
        judge.train_baseline(setup)
    cache = TRAIN / "baseline"
    before = {p: p.read_bytes() for p in cache.glob("*.toml")}
    assert bool(before) == warm

    def refuse(cards, genes):
        raise PlanError("invalid baseline")

    monkeypatch.setattr(judge, "plan", refuse)
    monkeypatch.setattr(sim, "play_matches", _no_matches)
    for _ in range(2):
        with pytest.raises(ValueError, match="baseline failed planning gate: invalid baseline"):
            judge.train_baseline(setup)
        assert {p: p.read_bytes() for p in cache.glob("*.toml")} == before


def test_judge_unexpected_plan_exception(setup, tiny, monkeypatch):
    """D-55: a plain ValueError is not a candidate rejection."""
    setup = replace(setup, thrive=replace(setup.thrive, less=setup.thrive.less[1:]))
    baseline = judge.train_baseline(setup)

    def broken(cards, genes):
        raise ValueError("unexpected error")

    monkeypatch.setattr(judge, "plan", broken)
    monkeypatch.setattr(sim, "play_matches", _no_matches)
    with pytest.raises(ValueError, match="unexpected error"):
        baseline.evaluate((Values(2, 3, 2), *baseline.genes[1:]))


def test_judge_candidate_workers(setup):
    """AC-M0-06, AC-M0-07: identical seeded survivor records and scores for one and two workers."""
    base = judge.train_baseline(setup, 2)
    genes = (Values(2, 3, 2), *base.genes[1:])
    first = base.evaluate(genes, 1)
    second = base.evaluate(genes, 2)
    assert first == second
    for style in (None, *STYLES):
        assert base.score(first, style) == base.score(second, style)


def test_judge_hash_seed(tmp_path):
    """AC-M0-06: cold scoring and cache serialization agree across fresh interpreters."""
    script = """
import os
import sys
from dataclasses import replace
from pathlib import Path

from sporo0 import judge
from sporo0.config import Values, load_setup
from sporo0.inputs import Inputs, Pairing, load_train

setup = load_setup(Path("examples/cardgame.toml"))
setup = replace(setup, thrive=replace(setup.thrive, baseline=str(Path(setup.thrive.baseline).resolve())))
train = load_train(Path("data/train"))
decks = tuple(train.decks[i] for i in (0, 1, 10, 11, 20, 21))
pairs = ((0, 10), (10, 20), (20, 1), (1, 11), (11, 21), (21, 0), (0, 1), (10, 11), (20, 21))
schedule = tuple(Pairing(a, b, i % 2, 100 + i) for i, (a, b) in enumerate(pairs))
judge.load_train = lambda path: Inputs("train", 1, decks, schedule)
os.chdir(sys.argv[1])
base = judge.train_baseline(setup, 1)
result = base.evaluate((Values(2, 3, 2), *base.genes[1:]), 1)
print(base.score(result).value.hex())
"""

    def cold(seed):
        root = tmp_path / seed
        root.mkdir()
        run = subprocess.run(
            [sys.executable, "-c", script, str(root)],
            env={"PYTHONHASHSEED": seed},
            check=True,
            capture_output=True,
            text=True,
            timeout=20,
        )
        score = run.stdout.strip()
        assert float.fromhex(score).hex() == score
        (path,) = (root / TRAIN / "baseline").glob("*.toml")
        raw = path.read_bytes()
        assert len(tomllib.loads(raw.decode())["records"]) == 6
        return score, raw

    assert cold("1") == cold("42")


@pytest.mark.parametrize("target", ["promotion", "ProMoTion"])
@pytest.mark.parametrize("redirect", ["directory", "file"])
def test_ac_m0_05_cache_redirect(setup, monkeypatch, target, redirect):
    """AC-M0-05: train refuses redirects at either level before reading, writing or simulating."""
    destination = Path("data", target).absolute()
    destination.mkdir(exist_ok=True)
    link = TRAIN / "baseline"
    if redirect == "file":
        link.mkdir()
        identity = judge.cache_identity(load_train(TRAIN), judge.baseline_genes(setup))
        link /= judge.cache_name(identity)
        destination /= "cache.toml"
        destination.write_bytes(b"must not read this")
    link.symlink_to(destination, target_is_directory=redirect == "directory")
    monkeypatch.setattr(sim, "play_matches", _no_matches)
    with pytest.raises(PermissionError, match="promotion"):
        judge.train_baseline(setup)


@pytest.mark.parametrize("redirect", ["directory", "file"])
def test_judge_local_cache_symlinks(setup, tiny, monkeypatch, redirect):
    """AC-M0-05: refuse symlinks even when their targets are inside train."""
    link = TRAIN / "baseline"
    if redirect == "file":
        link.mkdir()
        link /= judge.cache_name(judge.cache_identity(tiny, judge.baseline_genes(setup)))
    link.symlink_to("elsewhere", target_is_directory=redirect == "directory")
    monkeypatch.setattr(sim, "play_matches", _no_matches)
    with pytest.raises(PermissionError, match="symlink"):
        judge.train_baseline(setup)


@pytest.mark.parametrize("operation", ["read", "write"])
def test_judge_promotion_cache_symlink(setup, tiny, monkeypatch, operation):
    """AC-M0-05: reject promotion redirects on lookup and after a cold simulation."""
    setup = replace(setup, thrive=replace(setup.thrive, less=setup.thrive.less[1:]))
    link = TRAIN / "baseline"
    destination = (PROMOTION / "baseline").absolute()
    if operation == "read":
        judge.train_baseline(setup)
        link.rename(destination)
        link.symlink_to(destination, target_is_directory=True)
        monkeypatch.setattr(sim, "play_matches", _no_matches)
    else:
        destination.mkdir()
        play = sim.play_matches

        def redirect_after_play(*args):
            results = play(*args)
            link.symlink_to(destination, target_is_directory=True)
            return results

        monkeypatch.setattr(sim, "play_matches", redirect_after_play)
    with pytest.raises(PermissionError, match="promotion"):
        judge.train_baseline(setup)
    if operation == "write":
        assert link.is_symlink()
        assert not list(destination.iterdir())


def test_judge_cache_identity(setup, tiny, monkeypatch):
    """AC-M0-06: inputs, published cards, genes and both versions participate in the cache key."""
    genes = judge.baseline_genes(setup)
    identity = judge.cache_identity(tiny, genes)
    name = judge.cache_name(identity)
    assert name == judge.cache_name(judge.cache_identity(tiny, genes))
    for field in ("version", "scoring_version", "simulator_version"):
        assert name != judge.cache_name({**identity, field: 2})
    assert name != judge.cache_name(judge.cache_identity(replace(tiny, seed=9), genes))
    assert name != judge.cache_name(judge.cache_identity(tiny, (Values(2, 3, 2), *genes[1:])))
    monkeypatch.setattr(sim, "PUBLISHED", (*sim.PUBLISHED[:-1], replace(sim.PUBLISHED[-1], draw=10)))
    assert name != judge.cache_name(judge.cache_identity(tiny, genes))


@pytest.mark.parametrize(
    "problem", ["truncated", "identity", "schedule", "wins", "measure", "newline", "float", "checksum"]
)
def test_judge_bad_cache(setup, tiny, monkeypatch, problem):
    """AC-M0-06: refuse malformed, mismatched or altered caches without silently replacing them."""
    setup = replace(setup, thrive=replace(setup.thrive, less=setup.thrive.less[1:]))
    first = judge.train_baseline(setup)
    assert judge.train_baseline(setup) == first
    (path,) = (TRAIN / "baseline").glob("*.toml")
    raw = path.read_bytes()
    data = tomllib.loads(raw.decode())
    if problem == "identity":
        data["set_hash"] = "0" * 64
    elif problem == "schedule":
        data["records"][0]["matches"] += 1
    elif problem == "wins":
        data["records"][0]["wins"] -= 1
    elif problem == "float":
        data["records"][0]["wins"] = 2.0
    elif problem == "measure":
        data["distances"]["fast"] = (0.25).hex()
    del data["checksum"]
    payload = tomli_w.dumps(data).encode()
    checksum = sha256(payload).hexdigest()
    if problem == "checksum":
        checksum = "0" * 64
    broken = f'checksum = "{checksum}"\n'.encode() + payload
    if problem == "truncated":
        broken = raw[:30]
    elif problem == "newline":
        broken = raw + b"\n"
    assert broken != raw
    path.write_bytes(broken)
    monkeypatch.setattr(sim, "play_matches", _no_matches)
    with pytest.raises(ValueError, match="invalid baseline cache"):
        judge.train_baseline(setup)
    assert path.read_bytes() == broken
