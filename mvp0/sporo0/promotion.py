"""Promotion-only input access, evaluation and attempt log (INV-2, R-M0-11, R-M0-17, D-50, D-52)."""

import fcntl
import os
import re
import tomllib
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import TYPE_CHECKING

import tomli_w

from . import judge
from .config import Setup, Thrive
from .generate import generate
from .inputs import Inputs, hash_inputs, load_train, parse_inputs

if TYPE_CHECKING:
    from .search import SearchResult

_DIRECTORY = Path("data/promotion")
_LOG = Path("fossils/promotion_tests.toml")


def load_promotion(path: Path, train: Inputs | None = None) -> Inputs:
    raw = (path / "decks.toml").read_bytes(), (path / "pairings.toml").read_bytes()
    try:
        inputs = parse_inputs(raw, "promotion", train if train is not None else load_train(path.parent / "train"))
        # The headers participate in set_hash, so a seed change alone would otherwise buy another attempt.
        if generate("promotion", inputs.seed).encode() != raw:
            raise ValueError(f"does not match seed {inputs.seed}")
    except ValueError as error:
        raise ValueError(f"promotion set {hash_inputs(raw)}: {error}") from error
    return inputs


def promotion_baseline(setup: Setup, workers: int | None = None) -> judge.Baseline:
    return _baseline(load_promotion(_DIRECTORY), setup.thrive, judge.baseline_genes(setup), workers)


def _baseline(inputs: Inputs, thrive: Thrive, genes: judge.Genes, workers: int | None) -> judge.Baseline:
    identity = judge.cache_identity(inputs, genes)
    path = _DIRECTORY / "baseline" / judge.cache_name(identity)
    raw = path.read_bytes() if path.exists() else None
    baseline = judge.prepare_baseline(inputs, thrive, genes, identity, raw, workers)
    if raw is None:
        judge.save_baseline(path, identity, baseline.result)
    return baseline


def _evaluate(run: "SearchResult", inputs: Inputs, workers: int | None) -> judge.PromotionResult:
    try:
        baseline = _baseline(inputs, run.thrive, run.baseline.genes, workers)
        candidate = baseline.evaluate(run.proposal.evaluation.genes, workers)
        if candidate is None:
            raise ValueError("promotion proposal failed a must check")
    except judge.UndefinedScore:
        return judge.PromotionResult("undefined", None, None)
    return judge.bootstrap(inputs, run.thrive, baseline.result, candidate, run.identity.project_seed)


def _identity(run: "SearchResult", inputs: Inputs) -> dict:
    identity = run.identity
    return {
        "promotion_hash": inputs.set_hash,
        "train_hash": identity.train_hash,
        "setup_hash": identity.setup_hash,
        "baseline_hash": identity.baseline_hash,
        "cards_hash": identity.cards_hash,
        "run_id": identity.run_id,
        "project_seed": identity.project_seed,
        "seasons": identity.seasons,
        "genome_hash": run.proposal.evaluation.digest.hex(),
        "resamples": judge.RESAMPLES,
        "index": judge.TEST_INDEX,
        "minimum_gain": judge.MIN_GAIN.hex(),
    }


def _encode(rows: list[dict]) -> bytes:
    return tomli_w.dumps({"tests": rows}).encode()


def _number(value: str) -> float:
    number = float.fromhex(value)
    if number.hex() != value or not -float("inf") < number < float("inf"):
        raise ValueError("invalid score")
    return number


def _validate(row: dict, fields: tuple[str, ...]) -> None:
    if not isinstance(row, dict) or tuple(row) != (*fields, "lower", "whole", "verdict"):
        raise ValueError("unexpected fields")
    for key in fields:
        if (key.endswith("_hash") or key == "run_id") and not re.fullmatch("[0-9a-f]{64}", row[key]):
            raise ValueError(key)
    for key in ("project_seed", "seasons", "resamples", "index"):
        if type(row[key]) is not int:
            raise ValueError(key)
    if not 0 <= row["project_seed"] < 2**64 or not 1 <= row["seasons"] <= 2**32:
        raise ValueError("invalid run settings")
    if not 0 <= row["index"] < row["resamples"]:
        raise ValueError("invalid resampling settings")
    minimum = _number(row["minimum_gain"])
    if row["whole"] != "undefined":
        _number(row["whole"])
    if row["lower"] == "undefined":
        expected = "undefined"
    else:
        if row["whole"] == "undefined":
            raise ValueError("missing whole-set score")
        expected = "pass" if _number(row["lower"]) > minimum else "fail"
    if row["verdict"] != expected:
        raise ValueError("inconsistent verdict")


def _read(path: Path, fields: tuple[str, ...]) -> list[dict]:
    if not path.exists():
        return []
    raw = path.read_bytes()
    current = "unknown set"
    try:
        rows = tomllib.loads(raw.decode())["tests"]
        if not isinstance(rows, list) or not rows:
            raise ValueError("expected promotion rows")
        seen = set()
        for row in rows:
            current = row.get("promotion_hash", "unknown set") if isinstance(row, dict) else "unknown set"
            _validate(row, fields)
            if current in seen:
                raise ValueError("duplicate promotion set")
            seen.add(current)
        if _encode(rows) != raw:
            raise ValueError("noncanonical encoding")
        return rows
    except (ValueError, KeyError, TypeError, OverflowError) as error:
        raise ValueError(f"invalid promotion log ({current}): {error}") from error


def promote(run: "SearchResult", workers: int | None = None, *, log: Path = _LOG) -> judge.PromotionResult:
    """Serialize attempts across atomic log replacements by locking the containing directory."""
    inputs = load_promotion(_DIRECTORY, run.train)
    known = _identity(run, inputs)
    log.parent.mkdir(parents=True, exist_ok=True)
    directory = os.open(log.parent, os.O_RDONLY)
    try:
        fcntl.flock(directory, fcntl.LOCK_EX)
        rows = _read(log, tuple(known))
        previous = next((r for r in rows if r["promotion_hash"] == known["promotion_hash"]), None)
        if previous is not None and any(previous[k] != value for k, value in known.items()):
            raise ValueError(f"promotion set {inputs.set_hash} already used by another run or settings")
        result = _evaluate(run, inputs, workers)
        row = {
            **known,
            "lower": result.lower.hex() if result.lower is not None else "undefined",
            "whole": result.whole.hex() if result.whole is not None else "undefined",
            "verdict": result.verdict,
        }
        _validate(row, tuple(known))
        if previous is not None:
            if _encode([row]) != _encode([previous]):
                raise ValueError(f"promotion set {inputs.set_hash} gave a different result")
        else:
            with TemporaryDirectory(dir=log.parent) as tmp:
                target = Path(tmp) / log.name
                target.write_bytes(_encode([*rows, row]))
                target.replace(log)
        return result
    finally:
        os.close(directory)
