"""Promotion-only input access (INV-2, D-49, D-50)."""

from pathlib import Path

from . import judge
from .config import Setup
from .inputs import Inputs, load_train, parse_inputs


def load_promotion(path: Path) -> Inputs:
    raw = (path / "decks.toml").read_bytes(), (path / "pairings.toml").read_bytes()
    return parse_inputs(raw, "promotion", load_train(path.parent / "train"))


def promotion_baseline(setup: Setup, workers: int | None = None) -> judge.Baseline:
    directory = Path("data/promotion")
    genes = judge.baseline_genes(setup)
    inputs = load_promotion(directory)
    identity = judge.cache_identity(inputs, genes)
    path = directory / "baseline" / judge.cache_name(identity)
    raw = path.read_bytes() if path.exists() else None
    baseline = judge.prepare_baseline(inputs, setup.thrive, genes, identity, raw, workers)
    if raw is None:
        judge.save_baseline(path, identity, baseline.result)
    return baseline
