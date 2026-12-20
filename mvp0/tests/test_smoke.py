"""Smoke test: the package imports and the example setup file parses."""

import importlib
import tomllib
from dataclasses import FrozenInstanceError, asdict
from pathlib import Path

import pytest
import tomli_w

from sporo0.config import load_setup

MVP0 = Path(__file__).resolve().parent.parent
MODULES = ["config", "locm", "sim", "body", "judge", "search", "fossil", "cli"]


def test_modules_import():
    """AC-M0-03: step 1 modules are importable without the parity extra."""
    for name in MODULES:
        module = importlib.import_module(f"sporo0.{name}")
        assert module.__doc__, f"sporo0.{name} has no docstring"


# step 1, setup
def test_cardgame_setup_file_parses():
    """AC-M0-03: the immutable setup retains the complete example."""
    path = MVP0 / "examples/cardgame.toml"
    setup = load_setup(path)
    data = asdict(setup)
    for table, keys in (("seed", ["genes"]), ("thrive", ["must", "less", "more"])):
        for key in keys:
            data[table][key] = [{k: v for k, v in row.items() if v is not None} for row in data[table][key]]
    assert data == tomllib.loads(path.read_text())
    assert setup.habitat.matches_per_season == 3480
    assert setup.run.project_seed == 42
    with pytest.raises(FrozenInstanceError):
        setup.seed.genes[0].max = 1


@pytest.mark.parametrize(
    ("key", "value"),
    [
        ("extra", {}),
        ("habitat.extra", 1),
        ("habitat.name", None),
        ("breed", None),
        ("run.seasons", True),
        ("run.seasons", 0),
        ("run.seasons", 2**32 + 1),
        ("run.mode", "live"),
        ("thrive.population", 2),
        ("thrive.population", 2**32 + 1),
        ("thrive.must", []),
        ("thrive.must.0.value", 41),
        ("breed.parents_top_pct", 0),
        ("breed.parents_top_pct", 101),
        ("breed.mutate_pct", -1),
        ("breed.mutate_pct", 101),
        ("breed.mix_from_parents", 3),
        ("niches.by", "deck"),
        ("run.project_seed", -1),
        ("seed.genes", "cost"),
        ("seed.genes.0.name", "energy"),
        ("seed.genes.0.each", "card"),
        ("seed.genes.0.min", 13),
        ("seed.genes.0.min", 12),
        ("seed.genes.1.min", 12),
        ("seed.genes.2.min", 12),
        ("seed.genes.0.max", 11),
        ("thrive.must.0.check", "unknown"),
        ("thrive.less.0.extra", 2),
        ("thrive.more.0.weight", 1.5),
        ("thrive.less.1.scale", "40"),
        ("thrive.must.0", "sentence"),
        ("thrive.baseline", "missing.toml"),
        ("thrive.baseline", None),
        ("fossil", 2),
    ],
)
def test_setup_rejects_invalid_key(tmp_path, key, value):
    """AC-M0-03: identify wrong tables, keys, types and invalid baselines (R-LANG-05)."""
    data = tomllib.loads((MVP0 / "examples/cardgame.toml").read_text())
    *parts, last = key.split(".")
    target = data
    for part in parts:
        target = target[int(part)] if part.isdigit() else target[part]
    if value is None:
        del target[last]
    else:
        target[int(last) if last.isdigit() else last] = value
    path = tmp_path / "bad.toml"
    path.write_text(tomli_w.dumps(data))
    with pytest.raises(ValueError) as error:
        load_setup(path)
    if key == "seed.genes.0.max":
        assert "thrive.baseline" in str(error.value) and "cost" in str(error.value)
    else:
        assert all(part in str(error.value) for part in key.split(".") if not part.isdigit())


def test_train_and_promotion_sets_are_apart():
    """Step 1 smoke check for the separate input directories used by AC-M0-05."""
    assert (MVP0 / "data" / "train").is_dir()
    assert (MVP0 / "data" / "promotion").is_dir()


@pytest.fixture
def setup_file(tmp_path):
    data = tomllib.loads((MVP0 / "examples/cardgame.toml").read_text())

    def write():
        path = tmp_path / "setup.toml"
        path.write_text(tomli_w.dumps(data))
        return path

    return data, write


@pytest.mark.parametrize("route", ["direct", "file", "directory"])
def test_setup_blocks_promotion_before_open(tmp_path, monkeypatch, setup_file, route):
    """AC-M0-03, AC-M0-05: even a symlink to promotion data must never be opened as a baseline."""
    data, write = setup_file
    monkeypatch.chdir(tmp_path)
    protected = Path("data/promotion/pairings.toml")
    protected.parent.mkdir(parents=True)
    protected.touch()
    path = protected
    if route == "file":
        path = Path("baseline.toml")
        path.symlink_to(protected)
    elif route == "directory":
        Path("alias").symlink_to(protected.parent, target_is_directory=True)
        path = Path("alias/pairings.toml")
    data["thrive"]["baseline"] = str(path)
    setup = write()
    original = Path.open

    def guard(self, *args, **kwargs):
        if self.resolve() == protected.resolve():
            pytest.fail("opened a promotion input")
        return original(self, *args, **kwargs)

    monkeypatch.setattr(Path, "open", guard)
    with pytest.raises(ValueError, match=r"thrive\.baseline.*promotion"):
        load_setup(setup)
    with pytest.raises(ValueError, match=r"setup.*promotion"):
        load_setup(path)


def test_setup_allowed_baseline_alias(tmp_path, setup_file):
    """AC-M0-03: a symlink outside promotion remains a valid baseline."""
    data, write = setup_file
    alias = tmp_path / "baseline.toml"
    alias.symlink_to(MVP0 / data["thrive"]["baseline"])
    data["thrive"]["baseline"] = str(alias)
    assert load_setup(write()).thrive.baseline == str(alias)


@pytest.mark.parametrize(
    ("index", "key", "bad"),
    [(0, "min", -1), (0, "max", 13), (1, "min", -1), (1, "max", 13), (2, "min", 0), (2, "max", 13)],
)
def test_setup_gene_bounds(tmp_path, setup_file, index, key, bad):
    """AC-M0-03: D-30 limits apply even when the baseline fits a widened range."""
    data, write = setup_file
    data["seed"]["genes"][index][key] = bad
    if index == 0 and key == "min":
        baseline = tomllib.loads((MVP0 / data["thrive"]["baseline"]).read_text())
        baseline["creatures"]["83"]["cost"] = -1
        path = tmp_path / "negative.toml"
        path.write_text(tomli_w.dumps(baseline))
        data["thrive"]["baseline"] = str(path)
    with pytest.raises(ValueError, match=rf"seed\.genes\[{index}\]\.{key}"):
        load_setup(write())


@pytest.mark.parametrize("direction", ["less", "more"])
def test_setup_unknown_measure(setup_file, direction):
    """AC-M0-03: both lists must name registered MVP 0 measures."""
    data, write = setup_file
    data["thrive"][direction][0]["measure"] = "unknown"
    with pytest.raises(ValueError, match=rf"thrive\.{direction}\[0\]\.measure"):
        load_setup(write())


@pytest.mark.parametrize(
    ("direction", "index", "scale"),
    [("less", 1, None), ("less", 1, 0), ("less", 1, -1), ("more", 0, 1), ("less", 0, 0)],
)
def test_setup_scale_rules(setup_file, direction, index, scale):
    """AC-M0-03: enforce known baseline scales and reject nonpositive units (R-LANG-09)."""
    data, write = setup_file
    line = data["thrive"][direction][index]
    if scale is None:
        del line["scale"]
    else:
        line["scale"] = scale
    with pytest.raises(ValueError, match=rf"thrive\.{direction}\[{index}\]\.scale"):
        load_setup(write())


@pytest.mark.parametrize("failure", ["nul", "utf8"])
def test_setup_baseline_read_error(tmp_path, setup_file, failure):
    """AC-M0-03: baseline path and decoding errors name the setup key."""
    data, write = setup_file
    path = tmp_path / "bad.toml"
    path.write_bytes(b"\xff")
    data["thrive"]["baseline"] = str(path) + ("\x00" if failure == "nul" else "")
    with pytest.raises(ValueError, match=r"thrive\.baseline"):
        load_setup(write())
