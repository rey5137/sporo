"""Reads the TOML setup file (`habitat`, `seed`, `thrive`, `breed`, `niches`, `run`, `fossil`).

The keys follow the Sporo setup language so the move to the real language in MVP 1 is simple. Owns R-M0-02 and
R-LANG-03..05, R-LANG-08..09 and the setup side of INV-2 (`docs/spec/concept/12-setup-language.md`).
"""

import os
import stat
import tomllib
from dataclasses import MISSING, dataclass, fields
from hashlib import sha256
from pathlib import Path
from typing import get_args, get_origin

from .locm import load_cards

_GENE_BOUNDS = {"cost": (0, 12), "attack": (0, 12), "defense": (1, 12)}
_MEASURES = {"distance_from_50pct_win_rate", "changes_from_current_cards", "decks_played"}


@dataclass(frozen=True)
class Habitat:
    name: str
    input: str
    simulate: str
    matches_per_season: int


@dataclass(frozen=True)
class Gene:
    name: str
    each: str
    min: int
    max: int


@dataclass(frozen=True)
class Seed:
    name: str
    genes: tuple[Gene, ...]


@dataclass(frozen=True)
class Must:
    check: str
    value: int


@dataclass(frozen=True)
class Measure:
    measure: str
    weight: int
    scale: int | None = None


@dataclass(frozen=True)
class Thrive:
    must: tuple[Must, ...]
    less: tuple[Measure, ...]
    more: tuple[Measure, ...]
    population: int
    baseline: str


@dataclass(frozen=True)
class Breed:
    parents_top_pct: int
    mutate_pct: int
    mix_from_parents: int


@dataclass(frozen=True)
class Niches:
    by: str


@dataclass(frozen=True)
class Run:
    project_seed: int
    seasons: int
    mode: str


@dataclass(frozen=True)
class Fossil:
    every: str


@dataclass(frozen=True)
class Setup:
    habitat: Habitat
    seed: Seed
    thrive: Thrive
    breed: Breed
    niches: Niches
    run: Run
    fossil: Fossil


@dataclass(frozen=True, slots=True)
class Values:
    cost: int
    attack: int
    defense: int


@dataclass(frozen=True)
class SetupSnapshot:
    setup: Setup
    baseline: tuple[Values, ...]
    setup_hash: str
    baseline_hash: str


def _record(cls, value, path):
    if not isinstance(value, dict):
        raise ValueError(f"{path} expected a table")
    schema = fields(cls)
    unknown = sorted(value.keys() - {field.name for field in schema})
    if unknown:
        raise ValueError(f"{path}.{unknown[0]} unknown key")
    result = {}
    for field in schema:
        key = field.name
        location = f"{path}.{key}"
        if key not in value:
            if field.default is not MISSING:
                continue
            raise ValueError(f"{location} missing key")
        item = value[key]
        expected = field.type
        if get_origin(expected) is tuple:
            if not isinstance(item, list):
                raise ValueError(f"{location} expected an array")
            model = get_args(expected)[0]
            result[key] = tuple(_record(model, row, f"{location}[{i}]") for i, row in enumerate(item))
        elif expected in (str, int, int | None):
            # bool is an int subclass, but a TOML boolean is never an integer.
            kind = str if expected is str else int
            if type(item) is not kind:
                raise ValueError(f"{location} expected {kind.__name__}")
            result[key] = item
        else:
            result[key] = _record(expected, item, location)
    return cls(**result)


def train_safe_path(path: Path) -> Path:
    resolved = path.resolve()
    # INV-2 applies to both the working directory and absolute paths into a data tree.
    protected = Path("data/promotion").resolve()
    for parent in (resolved, *resolved.parents):
        in_tree = tuple(part.casefold() for part in parent.parts[-2:]) == ("data", "promotion")
        if in_tree or parent == protected or (protected.exists() and parent.exists() and parent.samefile(protected)):
            raise PermissionError("promotion inputs are reserved for the promotion test")
    return resolved


def _in_promotion(info: os.stat_result, directory: Path, visited: set[tuple[int, int]]) -> bool:
    # Follow directory aliases once per identity, inspecting metadata only (INV-2).
    try:
        current = directory.stat()
        identity = current.st_dev, current.st_ino
        if identity in visited:
            return False
        visited.add(identity)
        entries = os.scandir(directory)
    except FileNotFoundError:
        return False
    with entries:
        for entry in sorted(entries, key=lambda item: item.name):
            try:
                if entry.is_dir():
                    if _in_promotion(info, Path(entry.path), visited):
                        return True
                elif os.path.samestat(info, entry.stat()):
                    return True
            except FileNotFoundError:
                continue
    return False


def read_guarded_bytes(path: Path) -> bytes:
    """Check the opened file after train_safe_path has checked its ancestors (INV-2)."""
    with open(path, "rb", opener=lambda name, flags: os.open(name, flags | os.O_NOFOLLOW)) as source:
        info = os.fstat(source.fileno())
        if stat.S_ISREG(info.st_mode) and info.st_nlink > 1:
            raise PermissionError(f"{path}: hard links are refused to protect promotion inputs")
        if _in_promotion(info, Path("data/promotion"), set()):
            raise PermissionError(f"{path}: promotion inputs are reserved for the promotion test")
        return source.read()


def _read_toml(path: Path, key: str) -> tuple[dict, str]:
    try:
        raw = read_guarded_bytes(train_safe_path(path))
        return tomllib.loads(raw.decode("utf-8")), sha256(raw).hexdigest()
    except (OSError, ValueError, RuntimeError) as error:
        raise ValueError(f"{key} cannot read {path}: {error}") from error


def load_baseline(path: Path, genes: tuple[Gene, ...]) -> tuple[Values, ...]:
    """Read the 116 triples in published creature id order (R-LANG-05)."""
    data, _ = _read_toml(path, "thrive.baseline")
    return _parse_baseline(data, genes)


def _parse_baseline(data: dict, genes: tuple[Gene, ...]) -> tuple[Values, ...]:
    published = tuple(c for c in load_cards() if c.kind == "creature")
    ids = {str(c.id) for c in published}
    creatures = data.get("creatures")
    if set(data) != {"creatures"} or not isinstance(creatures, dict) or set(creatures) != ids:
        raise ValueError("thrive.baseline expected exactly the published creature ids in [creatures]")
    result = []
    for card in published:
        number = str(card.id)
        location = f"thrive.baseline.creatures.{number}"
        values = _record(Values, creatures[number], location)
        for gene in genes:
            if not gene.min <= getattr(values, gene.name) <= gene.max:
                raise ValueError(f"{location}.{gene.name} outside {gene.min}..{gene.max}")
        for name in ("cost", "attack", "defense"):
            expected = getattr(card, name)
            if getattr(values, name) != expected:
                raise ValueError(f"{location}.{name} expected published value {expected}")
        result.append(values)
    return tuple(result)


def _check_genes(genes: tuple[Gene, ...]) -> None:
    if sorted(g.name for g in genes) != sorted(_GENE_BOUNDS):
        raise ValueError("seed.genes.name expected cost, attack and defense once each")
    for index, gene in enumerate(genes):
        location = f"seed.genes[{index}]"
        if gene.each != "creature":
            raise ValueError(f"{location}.each expected creature")
        low, high = _GENE_BOUNDS[gene.name]
        for key, value in (("min", gene.min), ("max", gene.max)):
            if not low <= value <= high:
                raise ValueError(f"{location}.{key} outside {gene.name} range {low}..{high}")
        if gene.min >= gene.max:
            raise ValueError(f"{location}.min must be less than max for mutation")


def add_weight(total: float, weight: int, direction: str, index: int) -> float:
    """Accumulate in scoring order and name the first overflowing line (D-54)."""
    try:
        total += float(weight)
    except OverflowError as error:
        raise ValueError(f"thrive.{direction}[{index}].weight too large for float") from error
    if not -float("inf") < total < float("inf"):
        raise ValueError(f"thrive.{direction}[{index}].weight makes total weight nonfinite")
    return total


def _check_measures(thrive: Thrive) -> None:
    if not thrive.less and not thrive.more:
        raise ValueError("thrive needs at least one less or more line")
    weight = 0.0
    for direction, lines in (("less", thrive.less), ("more", thrive.more)):
        for index, line in enumerate(lines):
            location = f"thrive.{direction}[{index}]"
            if line.measure not in _MEASURES:
                raise ValueError(f"{location}.measure unknown measure {line.measure}")
            if line.weight <= 0:
                raise ValueError(f"{location}.weight must be positive")
            weight = add_weight(weight, line.weight, direction, index)
            # Only the distance measure needs match results to tell whether its baseline is zero.
            if line.measure == "changes_from_current_cards" and line.scale is None:
                raise ValueError(f"{location}.scale required for {line.measure}")
            if line.scale is not None:
                if line.scale <= 0:
                    raise ValueError(f"{location}.scale must be positive")
                if line.measure == "decks_played":
                    raise ValueError(f"{location}.scale forbidden for {line.measure}")


def check_counts(seasons: int, population: int) -> None:
    """The largest zero-based season or child number must fit u32be (R-M0-16)."""
    if not 3 <= population <= 2**32:
        raise ValueError("thrive.population outside 3..4294967296")
    if not 1 <= seasons <= 2**32:
        raise ValueError("run.seasons outside 1..4294967296")


def _check_search(setup: Setup) -> None:
    check_counts(setup.run.seasons, setup.thrive.population)
    if not 1 <= setup.breed.parents_top_pct <= 100:
        raise ValueError("breed.parents_top_pct outside 1..100")
    if not 0 <= setup.breed.mutate_pct <= 100:
        raise ValueError("breed.mutate_pct outside 0..100")
    if setup.breed.mix_from_parents != 2:
        raise ValueError("breed.mix_from_parents expected 2")
    if setup.niches.by != "play_style":
        raise ValueError("niches.by expected play_style")
    if setup.run.mode != "fast":
        raise ValueError("run.mode expected fast")
    # Every survivor must fit the 0..40 archive measure (R-M0-06).
    if not any(rule.value <= 40 for rule in setup.thrive.must):
        raise ValueError("thrive.must needs cards_changed_at_most with value at most 40")


def load_setup(path: Path) -> Setup:
    """Read the setup and check its baseline relative to the MVP 0 working directory."""
    return load_setup_snapshot(path).setup


def load_setup_snapshot(path: Path) -> SetupSnapshot:
    """Bind the setup and baseline to the exact bytes used for the run identity."""
    data, setup_hash = _read_toml(Path(path), "setup")
    setup = _record(Setup, data, "setup")
    _check_genes(setup.seed.genes)
    _check_measures(setup.thrive)
    for rule in setup.thrive.must:
        if rule.check != "cards_changed_at_most":
            raise ValueError(f"thrive.must.check unknown check {rule.check}")
    _check_search(setup)
    if not 0 <= setup.run.project_seed < 2**64:
        raise ValueError("run.project_seed outside unsigned 64-bit range")
    data, baseline_hash = _read_toml(Path(setup.thrive.baseline), "thrive.baseline")
    baseline = _parse_baseline(data, setup.seed.genes)
    from .inputs import load_train

    if setup.habitat.matches_per_season != len(load_train(Path("data/train")).pairings):
        raise ValueError("habitat.matches_per_season differs from train match count")
    return SetupSnapshot(setup, baseline, setup_hash, baseline_hash)
