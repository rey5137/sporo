"""Promotion-only input access (INV-2, D-49)."""

from pathlib import Path

from .inputs import Inputs, load_train, parse_inputs


def load_promotion(path: Path) -> Inputs:
    raw = (path / "decks.toml").read_bytes(), (path / "pairings.toml").read_bytes()
    return parse_inputs(raw, "promotion", load_train(path.parent / "train"))
