"""Guarded reads at the train, setup and fossil entry points (INV-2, AC-M0-05, AC-M0-15, AC-M0-16)."""

import builtins
import errno
import io
import os
from dataclasses import replace
from functools import partial
from pathlib import Path
from shutil import copyfile
from unittest.mock import MagicMock

import pytest

from sporo0 import fossil, judge, search, sim
from sporo0.config import load_setup
from sporo0.inputs import hash_inputs, load_train, parse_inputs
from sporo0.promotion import load_promotion

ROOT = Path(__file__).resolve().parents[1]
TRAIN = Path("data/train")
PROMOTION = Path("data/promotion")
SETUP = Path("examples/cardgame.toml")
BASELINE = Path("examples/baseline_cards.toml")


@pytest.fixture
def workspace(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    for path in (SETUP, BASELINE, TRAIN / "decks.toml", TRAIN / "pairings.toml"):
        path.parent.mkdir(parents=True, exist_ok=True)
        copyfile(ROOT / path, path)
    monkeypatch.setattr(sim, "play_matches", lambda *a, **kw: pytest.fail("unexpected simulation"))


@pytest.mark.parametrize("field", ["deck", "match_seed"])
def test_ac_m0_15_spliced_train(workspace, field):
    """AC-M0-15: a well-formed train set containing a held-out deck or match seed never reaches simulation."""
    setup = load_setup(SETUP)
    train = load_train(TRAIN)
    promotion = load_promotion(ROOT / PROMOTION, train)
    if field == "deck":
        changed = replace(train, decks=(promotion.decks[0], *train.decks[1:]))
    else:
        pair = replace(train.pairings[0], match_seed=promotion.pairings[0].match_seed)
        changed = replace(train, pairings=(pair, *train.pairings[1:]))
    raw = changed.encode()
    assert parse_inputs(raw, "train") == changed
    (TRAIN / "decks.toml").write_bytes(raw[0])
    (TRAIN / "pairings.toml").write_bytes(raw[1])
    for attempt in (partial(judge.train_baseline, setup), partial(search.run_search, SETUP, 1, 2, 3)):
        with pytest.raises(ValueError, match=rf"{hash_inputs(raw)}.*uv run sporo0 inputs"):
            attempt()
    assert not (TRAIN / "baseline").exists()


@pytest.mark.parametrize("file", ["decks.toml", "pairings.toml"])
def test_ac_m0_15_hash_before_parse(workspace, file):
    """AC-M0-15: even a deeply nested array must give the observed digest and regeneration command."""
    (TRAIN / file).write_bytes(b"x = " + b"[" * 1500 + b"]" * 1500)
    raw = (TRAIN / "decks.toml").read_bytes(), (TRAIN / "pairings.toml").read_bytes()
    with pytest.raises(ValueError, match=rf"train set {hash_inputs(raw)}: does not match seed 1.*uv run sporo0 inputs"):
        load_train(TRAIN)


def watch_reads(monkeypatch, protected):
    # Watch both Path.open and the guarded opener, identifying the descriptor even under an alias.
    target = protected.stat()
    original = io.open
    opened = []

    def watch(*args, **kwargs):
        stream = original(*args, **kwargs)
        if os.path.samestat(target, os.fstat(stream.fileno())):
            opened.append(stream)
            stream.read = lambda *a, **kw: pytest.fail("read protected bytes")
        return stream

    monkeypatch.setattr(io, "open", watch)
    monkeypatch.setattr(builtins, "open", watch)
    return opened


@pytest.fixture(params=["decks", "pairings", "setup", "baseline", "cache", "fossil", "publish"])
def guarded_read(workspace, request):
    route = request.param
    if route in ("decks", "pairings"):
        path = TRAIN / f"{route}.toml"
        attempt = partial(load_train, TRAIN)
    elif route in ("setup", "baseline"):
        path = SETUP if route == "setup" else BASELINE
        attempt = partial(load_setup, SETUP)
    elif route == "cache":
        setup = load_setup(SETUP)
        identity = judge.cache_identity(load_train(TRAIN), judge.baseline_genes(setup))
        path = TRAIN / "baseline" / judge.cache_name(identity)
        path.parent.mkdir()
        path.touch()
        attempt = partial(judge.train_baseline, setup)
    else:
        record = fossil.read(ROOT / "tests/fixtures/fossil-v1.toml")
        path = fossil.publish(record)
        attempt = partial(fossil.read, path) if route == "fossil" else partial(fossil.publish, record)

    return path, attempt, ValueError if route in ("setup", "baseline") else PermissionError


def test_ac_m0_05_hard_link(guarded_read, monkeypatch):
    """AC-M0-05: refuse even valid bytes behind a hard link before reading or replacing the file."""
    path, attempt, error = guarded_read
    PROMOTION.mkdir()
    protected = PROMOTION / "decks.toml"
    protected.hardlink_to(path)
    opened = watch_reads(monkeypatch, protected)
    with pytest.raises(error, match="hard links.*promotion"):
        attempt()
    assert len(opened) == 1 and opened[0].closed
    assert path.samefile(protected)


def test_ac_m0_05_directory_alias(guarded_read, monkeypatch):
    """AC-M0-05: a directory symlink can expose just the guarded file through a second alias."""
    path, attempt, error = guarded_read
    outside = Path("outside")
    outside.mkdir()
    (outside / "alias").symlink_to(path.resolve())
    PROMOTION.mkdir()
    (PROMOTION / "other").symlink_to(outside.resolve(), target_is_directory=True)
    assert path.stat().st_nlink == 1
    opened = watch_reads(monkeypatch, path)
    with pytest.raises(error, match="promotion inputs are reserved"):
        attempt()
    assert len(opened) == 1 and opened[0].closed


@pytest.mark.parametrize("alias", ["local", "promotion", "directory"])
def test_ac_m0_05_file_identity(workspace, monkeypatch, alias):
    """AC-M0-05: link count and promotion identity each suffice on their own."""
    path = TRAIN / "decks.toml"
    if alias == "local":
        Path("copy.toml").hardlink_to(path)
    elif alias == "directory":
        PROMOTION.mkdir()
        (PROMOTION / "outside").symlink_to(TRAIN.resolve(), target_is_directory=True)
        (TRAIN / "cycle").symlink_to(PROMOTION.resolve(), target_is_directory=True)
        assert path.stat().st_nlink == 1
    else:
        nested = PROMOTION / "baseline"
        nested.mkdir(parents=True)
        (nested / "alias.toml").symlink_to(path.resolve())
        assert path.stat().st_nlink == 1
    opened = watch_reads(monkeypatch, path)
    with pytest.raises(PermissionError, match="promotion"):
        load_train(TRAIN)
    assert len(opened) == 1 and opened[0].closed


def test_ac_m0_05_scan_order(workspace, monkeypatch):
    """AC-M0-05: an alias sorted before a denied directory wins in either scandir order."""
    PROMOTION.mkdir()
    (PROMOTION / "alias").symlink_to((TRAIN / "decks.toml").resolve())
    denied = PROMOTION / "denied"
    denied.mkdir()
    original = os.scandir

    def scan(path, *, reverse):
        if Path(path) == denied:
            raise PermissionError("cannot inspect denied directory")
        with original(path) as entries:
            listing = MagicMock()
            listing.__iter__.return_value = sorted(entries, key=lambda entry: entry.name, reverse=reverse)
            return listing

    messages = []
    for reverse in (False, True):
        monkeypatch.setattr(os, "scandir", partial(scan, reverse=reverse))
        with pytest.raises(PermissionError) as error:
            load_train(TRAIN)
        messages.append(str(error.value))
    assert messages[0] == messages[1]
    assert "promotion inputs are reserved" in messages[0]


def test_ac_m0_05_setup_directory_closed(workspace, monkeypatch):
    """AC-M0-05: a refused setup directory leaves no open descriptor."""
    original = os.open
    descriptors = []

    def capture(*args, **kwargs):
        fd = original(*args, **kwargs)
        descriptors.append(fd)
        return fd

    monkeypatch.setattr(os, "open", capture)
    with pytest.raises(ValueError, match="setup cannot read") as error:
        load_setup(SETUP.parent)
    assert isinstance(error.value.__cause__, IsADirectoryError)
    (fd,) = descriptors
    with pytest.raises(OSError) as closed:
        os.fstat(fd)
    assert closed.value.errno == errno.EBADF


def test_ac_m0_05_unreadable_metadata(workspace, monkeypatch):
    """AC-M0-05: an inaccessible promotion directory cannot be treated as absent."""
    PROMOTION.mkdir()
    original = os.scandir

    def denied(path):
        if Path(path).resolve() == PROMOTION.resolve():
            raise PermissionError("cannot inspect promotion")
        return original(path)

    monkeypatch.setattr(os, "scandir", denied)
    with pytest.raises(PermissionError, match="cannot inspect promotion"):
        load_train(TRAIN)


def test_ac_m0_16_train_alone(workspace):
    """AC-M0-16: guarded setup, baseline and train reads work without a promotion directory."""
    assert not PROMOTION.exists()
    assert load_setup(SETUP) == load_setup(SETUP)
    train = load_train(TRAIN)
    assert train == load_train(TRAIN)
    assert len(train.pairings) == 3480
    assert not PROMOTION.exists()
