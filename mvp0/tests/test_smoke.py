"""Smoke test: the package imports and the example setup file parses."""

import importlib
import tomllib
from pathlib import Path

MVP0 = Path(__file__).resolve().parent.parent
MODULES = ["config", "sim", "body", "judge", "search", "fossil", "cli"]


def test_modules_import():
    for name in MODULES:
        module = importlib.import_module(f"sporo0.{name}")
        assert module.__doc__, f"sporo0.{name} has no docstring"


def test_cardgame_setup_file_parses():
    with (MVP0 / "examples" / "cardgame.toml").open("rb") as f:
        setup = tomllib.load(f)
    assert setup["habitat"]["name"] == "CardGame"
    assert [g["name"] for g in setup["seed"]["genes"]] == ["attack", "cost"]
    assert (MVP0 / setup["thrive"]["baseline"]).is_file()
    assert setup["run"]["project_seed"] == 42


def test_train_and_promotion_sets_are_apart():
    assert (MVP0 / "data" / "train").is_dir()
    assert (MVP0 / "data" / "promotion").is_dir()
