"""Post-search promotion, replay identity and the recorded no (R-M0-11, R-M0-13, R-M0-17, D-52)."""

import fcntl
import os
import subprocess
import sys
import tomllib
from dataclasses import replace
from functools import cache
from hashlib import sha256
from itertools import combinations
from pathlib import Path
from shutil import copyfile
from unittest.mock import Mock

import pytest
import tomli_w

from sporo0 import cli, fossil, judge, promotion, search, sim
from sporo0.body import PlanError
from sporo0.config import load_setup
from sporo0.generate import generate
from sporo0.inputs import STYLES, Deck, Inputs, Pairing

ROOT = Path(__file__).resolve().parents[1]
SETUP = Path("examples/cardgame.toml")
LOG = Path("fossils/promotion_tests.toml")
ARGS = ["run", "--seasons", "1", "--population", "3", "--workers", "1"]


def _tiny(name, seed):
    decks = tuple(Deck(i, style, ()) for i, style in enumerate(STYLES))
    pairs = tuple(
        Pairing(a, b, j % 2, 10 * k + j) for k, (a, b) in enumerate(combinations(range(3), 2)) for j in range(10)
    )
    return Inputs(name, seed, decks, pairs)


def _install_train(monkeypatch):
    train = _tiny("train", 1)
    monkeypatch.setattr(judge, "load_train", lambda path: train)
    monkeypatch.setattr("sporo0.inputs.load_train", lambda path: train)
    original = judge._play
    genes = judge.baseline_genes(load_setup(SETUP))

    def play(inputs, current, workers):
        if inputs.name != "train":
            return original(inputs, current, workers)
        wins = (1, 11, 18) if current == genes else (9, 9, 12)
        return tuple(judge.Record(i, w, 20) for i, w in enumerate(wins))

    monkeypatch.setattr(judge, "_play", play)
    return train


@pytest.fixture
def workspace(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    Path("examples").mkdir()
    for file in (SETUP, Path("examples/baseline_cards.toml")):
        copyfile(ROOT / file, file)
    SETUP.write_text(SETUP.read_text().replace("matches_per_season = 3480", "matches_per_season = 30"))
    Path("data/train").mkdir(parents=True)
    Path("data/promotion").mkdir()


@cache
def _small_promotion(seed, size):
    """Project the same D-49 generator onto small schedules, caching only in tests."""
    full = generate("promotion", seed)
    decks = tuple(d for d in full.decks if d.id % 20 < size)
    if size == 1:
        decks = tuple(replace(d, id=i) for i, d in enumerate(decks))
        tiny = _tiny("promotion", seed)
        pairs = tuple(replace(p, match_seed=full.pairings[i].match_seed) for i, p in enumerate(tiny.pairings))
    else:
        pairs = tuple(
            p for i, p in enumerate(full.pairings) if i % 6 < 2 and p.deck_a % 20 < size and p.deck_b % 20 < size
        )
    return Inputs("promotion", seed, decks, pairs)


def _install_promotion(patch, train, seed=2, size=1):
    inputs = _small_promotion(seed, size)
    for name, raw in zip(("decks.toml", "pairings.toml"), inputs.encode(), strict=True):
        (Path("data/promotion") / name).write_bytes(raw)

    def parse(raw, name, excluded):
        assert name == "promotion" and excluded is train
        declared = int(tomllib.loads(raw[0].decode())["set_seed"])
        parsed = replace(inputs, seed=declared)
        assert parsed.encode() == raw
        return parsed

    def regenerate(name, declared):
        assert name == "promotion"
        return _small_promotion(declared, size)

    patch.setattr(promotion, "parse_inputs", parse)
    patch.setattr(promotion, "generate", regenerate)
    return inputs


@pytest.fixture
def attempt(workspace, monkeypatch):
    train = _install_train(monkeypatch)
    run = search.run_search(SETUP, 1, 1, 3)
    assert run == search.run_search(SETUP, 1, 1, 3)
    assert run.proposal.evaluation.genes != run.baseline.genes
    assert run.train is train and run.thrive.population == 3
    inputs = _install_promotion(monkeypatch, train)
    monkeypatch.setattr(search, "run_search", Mock(return_value=run))
    return run, inputs


def _play_fixture(monkeypatch, run, verdict):
    calls = []
    train_play = judge._play

    def play(inputs, genes, workers):
        if inputs.name == "train":
            return train_play(inputs, genes, workers)
        assert inputs.name == "promotion"
        calls.append((genes, workers))
        if genes == run.baseline.genes:
            wins = (1, 10, 19) if verdict != "undefined" else (10, 10, 10)
        else:
            assert genes == run.proposal.evaluation.genes
            wins = (9, 10, 11) if verdict == "pass" else (1, 10, 19)
        return tuple(judge.Record(i, w, 20) for i, w in enumerate(wins))

    monkeypatch.setattr(judge, "_play", play)
    return calls


@pytest.mark.parametrize("verdict", ["pass", "fail", "undefined"])
def test_promotion_cli(attempt, monkeypatch, capsys, verdict):
    """AC-M0-22, AC-M0-14: one proposal, one row even on replay, one immutable fossil only on pass."""
    run, inputs = attempt
    calls = _play_fixture(monkeypatch, run, verdict)
    SETUP.write_bytes(b"changed after search")
    Path(run.thrive.baseline).write_bytes(b"changed after search")
    results = []
    for workers in (1, 4):
        assert cli.main([*ARGS[:-1], str(workers)]) == 0
        search.run_search.assert_called_with(SETUP, workers, 1, 3)
        (archive,) = Path("runs").glob("*/archive.toml")
        output = capsys.readouterr().out
        assert str(archive) in output and run.proposal.evaluation.digest.hex() in output
        assert "recorded in fossils/promotion_tests.toml" in output
        assert ("Promotion passed" if verdict == "pass" else f"Promotion failed ({verdict})") in output
        payload = None
        if verdict == "pass":
            (path,) = LOG.parent.glob("sporo0-*.toml")
            assert str(path) in output and "No fossil written" not in output
            assert set(LOG.parent.iterdir()) == {LOG, path}
            payload = path.read_bytes()
            assert payload == (ROOT / "tests/fixtures/fossil-v1.toml").read_bytes()
            (row,) = tomllib.loads(LOG.read_text())["tests"]
            assert fossil.read(path) == fossil.from_run(run, row)
        else:
            assert "No fossil written" in output
            assert list(LOG.parent.iterdir()) == [LOG]
        results.append((LOG.read_bytes(), archive.read_bytes(), payload))
    assert results[0] == results[1]
    if verdict == "undefined":
        assert calls == [(run.baseline.genes, 1), (run.baseline.genes, 4)]
    else:
        assert calls == [
            (run.baseline.genes, 1),
            (run.proposal.evaluation.genes, 1),
            (run.proposal.evaluation.genes, 4),
        ]
    (row,) = tomllib.loads(LOG.read_text())["tests"]
    identity = run.identity
    expected = "undefined"
    if verdict != "undefined":
        original = tuple(judge.Record(i, w, 20) for i, w in enumerate((1, 10, 19)))
        improved = tuple(judge.Record(i, w, 20) for i, w in enumerate((9, 10, 11)))
        changes = run.proposal.evaluation.result.measures.changes_from_current_cards
        before = judge._aggregate(inputs, original, 0)
        after = judge._aggregate(inputs, improved if verdict == "pass" else original, changes)
        expected = judge.score(run.thrive, after, before).value.hex()
    assert row == {
        "promotion_hash": inputs.set_hash,
        "train_hash": run.train.set_hash,
        "setup_hash": identity.setup_hash,
        "baseline_hash": identity.baseline_hash,
        "cards_hash": identity.cards_hash,
        "run_id": identity.run_id,
        "project_seed": 42,
        "seasons": 1,
        "genome_hash": run.proposal.evaluation.digest.hex(),
        "resamples": 10000,
        "index": 500,
        "minimum_gain": (0.05).hex(),
        "lower": expected,
        "whole": expected,
        "verdict": verdict,
    }
    if verdict == "undefined":
        assert row["whole"] == "undefined"
    else:
        assert (float.fromhex(row["whole"]) > 0.05) == (verdict == "pass")


def test_promotion_refusal(attempt, monkeypatch, capsys):
    """AC-M0-22: a different effective population with identical genes is refused before play."""
    run, inputs = attempt
    _play_fixture(monkeypatch, run, "fail")
    assert cli.main(ARGS) == cli.main(ARGS) == 0
    original = LOG.read_bytes()
    evaluate = Mock(side_effect=AssertionError("played before checking identity"))
    monkeypatch.setattr(promotion, "_evaluate", evaluate)
    search.run_search.return_value = replace(run, identity=replace(run.identity, population=4))
    with pytest.raises(SystemExit) as error:
        cli.main(ARGS)
    assert error.value.code != 0 and inputs.set_hash in capsys.readouterr().err
    assert LOG.read_bytes() == original

    data = tomllib.loads(LOG.read_text())
    row = data["tests"][0]
    for key, value in (
        ("resamples", 9999),
        ("index", 499),
        ("minimum_gain", (0.04).hex()),
        ("genome_hash", "f" * 64),
        ("seasons", 2),
        ("project_seed", 43),
        ("baseline_hash", "0" * 64),
        ("cards_hash", "1" * 64),
        ("setup_hash", "2" * 64),
        ("train_hash", "3" * 64),
    ):
        raw = tomli_w.dumps({"tests": [{**row, key: value}]}).encode()
        LOG.write_bytes(raw)
        with pytest.raises(ValueError, match=inputs.set_hash):
            promotion.promote(run, 1)
        assert LOG.read_bytes() == raw
    assert not evaluate.called


def test_promotion_plan_error_leaves_set_available(attempt, monkeypatch):
    """AC-M0-07, AC-M0-22, D-55: a planning refusal precedes bootstrap and consumes no attempt."""
    run, inputs = attempt
    plan = judge.plan

    def refuse(cards, genes):
        if genes == run.proposal.evaluation.genes:
            raise PlanError("cannot plan proposal")
        return plan(cards, genes)

    with monkeypatch.context() as patch:
        patch.setattr(judge, "plan", refuse)
        bootstrap = Mock(side_effect=AssertionError("unexpected bootstrap"))
        patch.setattr(judge, "bootstrap", bootstrap)
        for _ in range(2):
            with pytest.raises(ValueError, match="promotion proposal failed .*planning gate"):
                promotion.promote(run, 1)
            assert not LOG.exists()
        bootstrap.assert_not_called()
    result = promotion.promote(run, 1)
    before = LOG.read_bytes()
    (row,) = tomllib.loads(before.decode())["tests"]
    assert row["promotion_hash"] == inputs.set_hash and row["verdict"] == result.verdict
    assert promotion.promote(run, 1) == result
    assert LOG.read_bytes() == before


def test_promotion_recomputed_scores(attempt, monkeypatch):
    """AC-M0-22: compare both recomputed scores, including when the verdict is unchanged."""
    run, inputs = attempt
    _play_fixture(monkeypatch, run, "fail")
    first = promotion.promote(run, 1)
    original = LOG.read_bytes()
    assert first == promotion.promote(run, 1)
    for key in ("lower", "whole"):
        monkeypatch.setattr(promotion, "_evaluate", Mock(return_value=replace(first, **{key: -0.5})))
        with pytest.raises(ValueError, match=inputs.set_hash):
            promotion.promote(run, 1)
        assert LOG.read_bytes() == original


def test_promotion_log_integrity(attempt, monkeypatch):
    """AC-M0-22: refuse malformed, noncanonical and duplicate rows even for a different set."""
    run, inputs = attempt
    _play_fixture(monkeypatch, run, "pass")
    assert promotion.promote(run, 1) == promotion.promote(run, 1)
    original = LOG.read_bytes()
    row = tomllib.loads(LOG.read_text())["tests"][0]
    monkeypatch.setattr(promotion, "_evaluate", Mock(side_effect=AssertionError("played with invalid log")))
    _install_promotion(monkeypatch, run.train, seed=3)
    invalid = [b"", b"invalid", original + b"\n", tomli_w.dumps({"tests": [row, row]}).encode()]
    for key, value in (
        ("seasons", True),
        ("lower", "nan"),
        ("index", 10000),
        ("run_id", "bad"),
        ("whole", 1.0),
        ("verdict", "fail"),
        ("extra", 1),
    ):
        invalid.append(tomli_w.dumps({"tests": [{**row, key: value}]}).encode())
    for raw in invalid:
        LOG.write_bytes(raw)
        with pytest.raises(ValueError, match="invalid promotion log"):
            promotion.promote(run, 1)
        assert LOG.read_bytes() == raw


def test_promotion_attempt_order(attempt, monkeypatch):
    """R-M0-17: preserve attempt order, including on replay and a failed atomic replacement."""
    run, inputs = attempt
    _play_fixture(monkeypatch, run, "fail")
    assert promotion.promote(run, 1) == promotion.promote(run, 1)
    first = LOG.read_bytes()
    other = _install_promotion(monkeypatch, run.train, seed=3)
    original_replace = Path.replace

    def interrupted(path, target):
        if target == LOG:
            raise OSError("interrupted")
        return original_replace(path, target)

    with monkeypatch.context() as patch:
        patch.setattr(Path, "replace", interrupted)
        with pytest.raises(OSError, match="interrupted"):
            promotion.promote(run, 1)
    assert LOG.read_bytes() == first and list(LOG.parent.iterdir()) == [LOG]
    assert promotion.promote(run, 1) == promotion.promote(run, 1)
    rows = tomllib.loads(LOG.read_text())["tests"]
    assert [r["promotion_hash"] for r in rows] == [inputs.set_hash, other.set_hash]
    assert LOG.read_bytes().startswith(first)


def test_promotion_missing(workspace, monkeypatch, capsys):
    """R-M0-11: the CLI must not skip a missing promotion set."""
    _install_train(monkeypatch)
    Path("data/promotion").rename("data/absent")
    for _ in range(2):
        with pytest.raises(SystemExit) as error:
            cli.main(ARGS)
        assert error.value.code != 0 and "data/promotion" in capsys.readouterr().err
        assert not LOG.exists()


def replay(workers: int, passing: bool) -> int:
    """Run actual matches on six decks per style or inject passing integer records."""
    with pytest.MonkeyPatch.context() as patch:
        train = _install_train(patch)
        if passing:
            _install_promotion(patch, train)
            run = search.run_search(SETUP, workers, 1, 3)
            _play_fixture(patch, run, "pass")
        else:
            _install_promotion(patch, train, size=6)
        return cli.main([*ARGS[:-1], str(workers)])


@pytest.mark.parametrize("passing", [False, True], ids=["actual", "passing"])
def test_promotion_process_replay(workspace, passing):
    """AC-M0-17, AC-M0-22, R-M0-13: cold/warm cache, independent hash seeds and one/four actual workers."""
    results = []
    directory = Path("data/promotion/baseline")
    for seed, workers, cold in (("1", 1, True), ("913", 4, True), ("42", 1, False)):
        assert directory.exists() == LOG.exists() == (not cold)
        subprocess.run(
            [
                sys.executable,
                "-c",
                f"from test_promotion import replay; raise SystemExit(replay({workers}, {passing}))",
            ],
            env={"PYTHONHASHSEED": seed, "PYTHONPATH": f"{ROOT}:{ROOT / 'tests'}"},
            check=True,
            timeout=120,
        )
        (cache_file,) = directory.glob("*.toml")
        payload = None
        if passing:
            (path,) = LOG.parent.glob("sporo0-*.toml")
            payload = path.read_bytes()
            assert payload == (ROOT / "tests/fixtures/fossil-v1.toml").read_bytes()
            if cold:
                path.rename(f"cold-{workers}.toml")
        (archive,) = Path("runs").glob("*/archive.toml")
        results.append((LOG.read_bytes(), cache_file.name, cache_file.read_bytes(), archive.read_bytes(), payload))
        if len(results) == 1:
            directory.rename("cold-one-worker")
            LOG.rename("cold-one-worker.toml")
    assert results[0] == results[1] == results[2]


def test_promotion_real_pass_worker_bytes(workspace, monkeypatch):
    """AC-M0-17: real baseline and proposal matches through independent cold publication."""
    train = _install_train(monkeypatch)
    # One deck per style. Seed 12 gives wins (12, 13, 5) before and (10, 14, 6) after.
    inputs = _install_promotion(monkeypatch, train, seed=12)
    matches = Mock(wraps=sim.play_matches)
    monkeypatch.setattr(sim, "play_matches", matches)
    results = []
    for workers in (1, 4):
        matches.reset_mock()
        assert cli.main([*ARGS[:-1], str(workers)]) == 0
        assert [(len(c.args[1]), c.args[2]) for c in matches.call_args_list] == [(30, workers)] * 2
        (path,) = LOG.parent.glob("sporo0-*.toml")
        (row,) = tomllib.loads(LOG.read_text())["tests"]
        assert row["verdict"] == "pass" and row["promotion_hash"] == inputs.set_hash
        (cache_file,) = Path("data/promotion/baseline").glob("*.toml")
        (archive,) = Path("runs").glob("*/archive.toml")
        results.append((path.name, path.read_bytes(), LOG.read_bytes(), cache_file.read_bytes(), archive.read_bytes()))
        if workers == 1:
            archive.rename("first-archive.toml")
            LOG.parent.rename("first-fossils")
            cache_file.parent.rename("first-baseline")
    assert results[0] == results[1]


@pytest.mark.parametrize("overflow", [False, True], ids=["zero-denominator", "nonfinite-index"])
def test_promotion_undefined_resample(attempt, monkeypatch, overflow):
    """R-M0-17: an undefined lower bound preserves the finite whole-set score in a consumed row."""
    run, inputs = attempt
    decks = tuple(Deck(i, STYLES[i // 2], ()) for i in range(6))
    pairs = inputs.pairings + tuple(
        replace(p, deck_a=p.deck_a + 3, deck_b=p.deck_b + 3, match_seed=p.match_seed + 30) for p in inputs.pairings
    )
    inputs = replace(inputs, decks=decks, pairings=pairs)
    monkeypatch.setattr(promotion, "load_promotion", lambda *args: inputs)
    if overflow:
        run = _huge_weight(run)

    def play(inputs, genes, workers):
        wins = (10, 15, 5, 10, 10, 10)
        if overflow:
            # Repeating decks 2 and 4 within their styles makes the gain -8, versus -0.8 overall.
            wins = (9, 10, 11, 1, 10, 19) if genes == run.baseline.genes else (1, 10, 19, 1, 10, 19)
        return tuple(judge.Record(i, w, 20) for i, w in enumerate(wins))

    monkeypatch.setattr(judge, "_play", play)
    result = promotion.promote(run, 1)
    assert result == promotion.promote(run, 1)
    (row,) = tomllib.loads(LOG.read_text())["tests"]
    assert row["verdict"] == row["lower"] == "undefined"
    assert row["whole"] == result.whole.hex()
    with pytest.raises(ValueError, match=inputs.set_hash):
        promotion.promote(replace(run, identity=replace(run.identity, seasons=2)), 1)


def test_promotion_serializes_attempts(attempt, monkeypatch):
    """D-52: a second writer cannot enter the critical section during evaluation or replacement."""
    run, _ = attempt
    _play_fixture(monkeypatch, run, "fail")
    evaluate = promotion._evaluate
    publish = Path.replace

    def check_locked():
        directory = os.open(LOG.parent, os.O_RDONLY)
        try:
            with pytest.raises(BlockingIOError):
                fcntl.flock(directory, fcntl.LOCK_EX | fcntl.LOCK_NB)
        finally:
            os.close(directory)

    def play(*args):
        check_locked()
        return evaluate(*args)

    def write(path, target):
        if target == LOG:
            check_locked()
        return publish(path, target)

    monkeypatch.setattr(promotion, "_evaluate", play)
    monkeypatch.setattr(Path, "replace", write)
    assert promotion.promote(run, 1) == promotion.promote(run, 1)


def test_promotion_train_seed_refusal_names_set(tmp_path):
    """R-M0-17: a train seed collision is rejected during parsing, before regeneration."""
    train = generate("train", 1)
    inputs = generate("promotion", 3)
    collision = replace(inputs.pairings[0], match_seed=train.pairings[0].match_seed)
    changed = replace(inputs, pairings=(collision, *inputs.pairings[1:]))
    for name, raw in zip(("decks.toml", "pairings.toml"), changed.encode(), strict=True):
        (tmp_path / name).write_bytes(raw)
    for _ in range(2):
        with pytest.raises(ValueError, match="invalid pairing or duplicate seed") as error:
            promotion.load_promotion(tmp_path, train)
        assert changed.set_hash in str(error.value)


def test_promotion_unparseable_set_hash(tmp_path):
    """R-M0-17: hash both length-prefixed files even when no Inputs record can be constructed."""
    raw = b"invalid", b"\xff"
    for name, data in zip(("decks.toml", "pairings.toml"), raw, strict=True):
        (tmp_path / name).write_bytes(data)
    expected = sha256(b"".join(len(data).to_bytes(8) + data for data in raw)).hexdigest()
    with pytest.raises(ValueError, match="invalid input records") as error:
        promotion.load_promotion(tmp_path, _tiny("train", 1))
    assert expected in str(error.value)


def test_promotion_relabelled_seed(attempt, monkeypatch):
    """R-M0-11: editing both seed headers cannot turn a consumed schedule into another attempt."""
    run, inputs = attempt
    _play_fixture(monkeypatch, run, "fail")
    assert promotion.promote(run, 1) == promotion.promote(run, 1)
    original = LOG.read_bytes()
    relabelled = replace(inputs, seed=3)
    for name, raw in zip(("decks.toml", "pairings.toml"), relabelled.encode(), strict=True):
        (Path("data/promotion") / name).write_bytes(raw)
    evaluate = Mock(wraps=promotion._evaluate)
    monkeypatch.setattr(promotion, "_evaluate", evaluate)
    for _ in range(2):
        with pytest.raises(ValueError, match=relabelled.set_hash):
            promotion.promote(run, 1)
    evaluate.assert_not_called()
    assert LOG.read_bytes() == original


def _huge_weight(run):
    distance, changes = run.thrive.less
    thrive = replace(run.thrive, less=(replace(distance, weight=10**308), changes))
    return replace(run, thrive=thrive)


def test_promotion_nonfinite_whole(attempt, monkeypatch):
    """R-M0-17: a huge distance weight can overflow before division by the sum of weights."""
    run, _ = attempt
    run = _huge_weight(run)

    def play(inputs, genes, workers):
        wins = (9, 10, 11) if genes == run.baseline.genes else (1, 10, 19)
        return tuple(judge.Record(i, w, 20) for i, w in enumerate(wins))

    monkeypatch.setattr(judge, "_play", play)
    result = promotion.promote(run, 1)
    assert result == judge.PromotionResult("undefined", None, None)
    original = LOG.read_bytes()
    (row,) = tomllib.loads(original.decode())["tests"]
    assert row["whole"] == row["lower"] == row["verdict"] == "undefined"
    assert promotion.promote(run, 1) == result and LOG.read_bytes() == original


def test_promotion_validates_before_write(attempt, monkeypatch):
    """R-M0-17: reject a contradictory new verdict before publishing any log bytes."""
    run, _ = attempt
    monkeypatch.setattr(promotion, "_evaluate", Mock(return_value=judge.PromotionResult("pass", 0.0, 0.0)))
    with pytest.raises(ValueError, match="inconsistent verdict"):
        promotion.promote(run, 1)
    assert not LOG.exists()


@pytest.fixture
def passed(attempt, monkeypatch):
    run, inputs = attempt
    _play_fixture(monkeypatch, run, "pass")
    assert cli.main(ARGS) == 0
    (path,) = LOG.parent.glob("sporo0-*.toml")
    before = LOG.read_bytes(), path.read_bytes()
    assert cli.main(ARGS) == 0
    assert (LOG.read_bytes(), path.read_bytes()) == before
    return run, inputs, path


def test_fossil_replay_plan_error(workspace, monkeypatch):
    """AC-M0-07, AC-M0-12: stop the golden replay before ranking or promotion."""
    real_play = judge._play
    _install_train(monkeypatch)
    baseline_play = judge._play
    path = ROOT / "tests/fixtures/fossil-v1.toml"
    before = path.read_bytes()
    record = fossil.read(path)

    def play(inputs, genes, workers):
        if genes == record.genes:
            return real_play(inputs, genes, workers)
        return baseline_play(inputs, genes, workers)

    planner = Mock(side_effect=PlanError("cannot plan fossil"))
    monkeypatch.setattr(judge, "_play", play)
    monkeypatch.setattr(judge, "plan", planner)
    monkeypatch.setattr(search, "_scored", Mock(side_effect=AssertionError("unexpected ranking")))
    monkeypatch.setattr(promotion, "replay", Mock(side_effect=AssertionError("unexpected promotion")))
    for workers in (1, 4):
        planner.reset_mock()
        with pytest.raises(ValueError, match="fossil failed .*planning gate"):
            fossil.replay(path, workers=workers)
        planner.assert_called_once_with(sim.PUBLISHED, record.genes)
        assert not LOG.exists() and path.read_bytes() == before


def test_fossil_replay(passed, monkeypatch):
    """AC-M0-12, AC-M0-22: replay both stages from copied bytes without search or publication."""
    run, _, path = passed
    before = LOG.read_bytes()
    copy = path.rename("copy.toml")
    custom = SETUP.rename("custom.toml")
    search.run_search.reset_mock()
    evaluate = Mock(wraps=promotion._evaluate)
    monkeypatch.setattr(promotion, "_evaluate", evaluate)
    play = Mock(wraps=judge._play)
    monkeypatch.setattr(judge, "_play", play)
    record = fossil.read(copy)
    assert fossil.replay(copy, custom, 1) == fossil.replay(copy, custom, 4) == record
    search.run_search.assert_not_called()
    assert evaluate.call_count == 2
    assert [(call.args[0].name, call.args[1]) for call in play.call_args_list] == [
        ("train", run.baseline.genes),
        ("train", record.genes),
        ("promotion", record.genes),
    ] * 2
    assert list(LOG.parent.iterdir()) == [LOG] and LOG.read_bytes() == before


@pytest.mark.parametrize("changed", ["setup", "baseline", "cards", "train", "promotion"])
def test_fossil_replay_inputs(passed, monkeypatch, changed):
    """AC-M0-12: each input identity must agree before promotion evaluation."""
    run, _, path = passed
    before = LOG.read_bytes(), path.read_bytes()
    if changed in ("setup", "baseline"):
        file = SETUP if changed == "setup" else Path(run.thrive.baseline)
        file.write_bytes(file.read_bytes() + b"\n")
    elif changed == "cards":
        monkeypatch.setattr(judge.sim, "PUBLISHED", tuple(reversed(judge.sim.PUBLISHED)))
    elif changed == "train":
        monkeypatch.setattr(fossil.inputs, "load_train", lambda path: replace(run.train, seed=9))
    else:
        _install_promotion(monkeypatch, run.train, seed=3)
    monkeypatch.setattr(promotion, "_evaluate", Mock(side_effect=AssertionError("played changed inputs")))
    for workers in (1, 4):
        with pytest.raises(ValueError, match=changed):
            fossil.replay(path, workers=workers)
    assert before == (LOG.read_bytes(), path.read_bytes())


@pytest.mark.parametrize("change", ["absent", "other", "failed", "identity"])
def test_fossil_requires_logged_pass(passed, monkeypatch, change):
    """AC-M0-22: a missing or mismatched pass cannot authorize a fresh attempt."""
    _, _, path = passed
    data = tomllib.loads(LOG.read_text())
    row = data["tests"][0]
    if change == "absent":
        LOG.rename("saved.toml")
    else:
        if change == "other":
            row["promotion_hash"] = "0" * 64
        elif change == "failed":
            row.update(lower=(0.0).hex(), verdict="fail")
        else:
            row["run_id"] = "0" * 64
        LOG.write_text(tomli_w.dumps(data))
    before = {p: p.read_bytes() for p in LOG.parent.iterdir()}
    monkeypatch.setattr(promotion, "_evaluate", Mock(side_effect=AssertionError("played without matching pass")))
    for workers in (1, 4):
        with pytest.raises(ValueError, match="no passing log row|already used"):
            fossil.replay(path, workers=workers)
    assert before == {p: p.read_bytes() for p in LOG.parent.iterdir()}


@pytest.mark.parametrize("changed", ["gate", "train", "baseline", "promotion", "log"])
def test_fossil_replay_results(passed, changed, monkeypatch):
    """AC-M0-12: enforce gates and compare exact recomputed train, fossil and log scores."""
    run, _, path = passed
    record = fossil.read(path)
    if changed == "gate":
        genes = tuple(replace(card, cost=(card.cost + 1) % 13) for card in run.baseline.genes)
        changes = judge.changes_from_current_cards(genes, run.baseline.genes)
        result = record.winner.result
        measures = replace(result.measures, changes_from_current_cards=changes)
        winner = replace(record.winner, result=replace(result, measures=measures))
        record = replace(record, genes=genes, winner=winner)
    elif changed == "train":
        winner = replace(record.winner, overall=replace(record.winner.overall, value=0.0))
        record = replace(record, winner=winner)
    elif changed == "baseline":
        original = replace(record.baseline, overall=replace(record.baseline.overall, value=-0.0))
        record = replace(record, baseline=original)
    elif changed == "promotion":
        record = replace(record, promotion=replace(record.promotion, whole=-0.0))
    else:
        data = tomllib.loads(LOG.read_text())
        data["tests"][0]["whole"] = (-0.0).hex()
        LOG.write_text(tomli_w.dumps(data))
    path.write_bytes(fossil.encode(record))
    before = LOG.read_bytes(), path.read_bytes()
    reason = {
        "gate": "fossil failed a must check",
        "train": "train results differ from fossil",
        "baseline": "train results differ from fossil",
        "promotion": "promotion results differ from fossil",
        "log": "different result",
    }[changed]
    play = Mock(wraps=judge._play)
    monkeypatch.setattr(judge, "_play", play)
    for workers in (1, 4):
        play.reset_mock()
        with pytest.raises(ValueError, match=reason):
            fossil.replay(path, workers=workers)
        if changed == "gate":
            play.assert_called_once_with(run.train, run.baseline.genes, workers)
    assert before == (LOG.read_bytes(), path.read_bytes())


def test_fossil_publication_recovery(attempt, monkeypatch, capsys):
    """AC-M0-22: log first, clean interruption, recover missing bytes, refuse conflicts and different runs."""
    run, inputs = attempt
    _play_fixture(monkeypatch, run, "pass")

    def interrupted(path, target):
        assert LOG.is_file() and not path.exists()
        assert target.read_bytes() == (ROOT / "tests/fixtures/fossil-v1.toml").read_bytes()
        raise OSError("interrupted")

    with monkeypatch.context() as patch:
        patch.setattr(Path, "hardlink_to", interrupted)
        with pytest.raises(SystemExit) as error:
            cli.main(ARGS)
        assert error.value.code != 0 and "interrupted" in capsys.readouterr().err
    before = LOG.read_bytes()
    assert list(LOG.parent.iterdir()) == [LOG]
    assert cli.main(ARGS) == 0
    (path,) = LOG.parent.glob("sporo0-*.toml")
    saved = path.rename("saved.toml")
    assert cli.main(ARGS) == 0
    assert path.read_bytes() == saved.read_bytes() and LOG.read_bytes() == before
    path.write_bytes(b"conflict")
    with pytest.raises(SystemExit) as error:
        cli.main(ARGS)
    assert error.value.code != 0 and path.name in capsys.readouterr().err
    search.run_search.return_value = replace(run, identity=replace(run.identity, population=4))
    with pytest.raises(SystemExit) as error:
        cli.main(ARGS)
    assert error.value.code != 0 and inputs.set_hash in capsys.readouterr().err
    assert set(LOG.parent.iterdir()) == {path, LOG}
    assert LOG.read_bytes() == before and path.read_bytes() == b"conflict"


def test_fossil_logged_snapshot(attempt, monkeypatch):
    """AC-M0-12: publication takes the immutable committed totals for this exact proposal."""
    run, _ = attempt
    _play_fixture(monkeypatch, run, "pass")
    first = promotion.promote_logged(run, 1)
    assert first == promotion.promote_logged(run, 4)
    (row,) = tomllib.loads(LOG.read_text())["tests"]
    assert first.row == row and first.result.verdict == "pass"
    with pytest.raises(TypeError):
        first.row["verdict"] = "fail"
    for key in ("run_id", "genome_hash"):
        with pytest.raises(ValueError, match="does not match proposal"):
            fossil.from_run(run, {**row, key: "0" * 64})
    candidate = promotion.Candidate(
        run.identity, run.train, run.thrive, run.baseline.genes, run.proposal.evaluation.genes
    )
    with pytest.raises(ValueError, match="no passing log row"):
        promotion.replay(candidate, None)
