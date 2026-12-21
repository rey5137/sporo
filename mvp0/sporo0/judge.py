"""Named gates, deck records, normalized scores and promotion statistics (INV-3, R-M0-05, R-M0-07, R-M0-10, D-50)."""

import tomllib
from collections import Counter
from dataclasses import asdict, dataclass
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory

import tomli_w

from . import sim
from .body import PlanError, plan
from .config import Setup, Thrive, Values, add_weight, load_baseline, read_guarded_bytes, train_safe_path
from .inputs import STYLES, Inputs, load_train
from .streams import Stream, genome_hash, promotion_key

RESAMPLES = 10_000
TEST_INDEX = 500
MIN_GAIN = 0.05


class UndefinedScore(ValueError):
    """R-M0-17: a draw with a missing denominator consumes the attempt."""


type Genes = tuple[Values, ...]


@dataclass(frozen=True)
class Record:
    id: int
    wins: int
    matches: int


@dataclass(frozen=True)
class Measures:
    distance_from_50pct_win_rate: float
    changes_from_current_cards: int
    decks_played: float


@dataclass(frozen=True)
class Result:
    records: tuple[Record, ...]
    measures: Measures
    distances: tuple[tuple[str, float], ...]


@dataclass(frozen=True)
class Score:
    normalized: tuple[float, ...]
    value: float


def _cards_changed_at_most(genes: Genes, baseline: Genes, limit: int) -> bool:
    changed = 0
    for current, original in zip(genes, baseline, strict=True):
        if current != original:
            changed += 1
    return changed <= limit


_CHECKS = {"cards_changed_at_most": _cards_changed_at_most}


def _failed_gate(thrive: Thrive, genes: Genes, baseline: Genes) -> str | None:
    for rule in thrive.must:
        if not _CHECKS[rule.check](genes, baseline, rule.value):
            return rule.check
    return None


def changes_from_current_cards(genes: Genes, baseline: Genes) -> int:
    if not genes:
        raise ValueError("expected at least one creature")
    total = 0
    for a, b in zip(genes, baseline, strict=True):
        total += abs(a.cost - b.cost) + abs(a.attack - b.attack) + abs(a.defense - b.defense)
    return total


def _rates(records: tuple[Record, ...]):
    if not records:
        raise ValueError("expected at least one deck")
    for deck in sorted(records, key=lambda d: d.id):
        if deck.matches <= 0 or not 0 <= deck.wins <= deck.matches:
            raise ValueError(f"deck {deck.id} needs positive matches and valid wins")
        yield deck.wins / deck.matches


def distance_from_50pct_win_rate(records: tuple[Record, ...]) -> float:
    total = 0.0
    for rate in _rates(records):
        total += abs(rate - 0.5)
    return total / len(records)


def decks_played(records: tuple[Record, ...]) -> float:
    sum_w = sum_w2 = 0.0
    for rate in _rates(records):
        x = max(0.0, rate - 0.40)
        w = x * x
        sum_w += w
        sum_w2 += w * w
    if sum_w == 0.0:
        raise UndefinedScore("decks_played needs positive total pick weight")
    return (sum_w * sum_w) / sum_w2


def _aggregate(inputs: Inputs, records: tuple[Record, ...], changes: int) -> Result:
    measures = Measures(distance_from_50pct_win_rate(records), changes, decks_played(records))
    distances = ()
    if inputs.name == "train":
        styles = {deck.id: deck.style for deck in inputs.decks}
        distances = tuple(
            (style, distance_from_50pct_win_rate(tuple(r for r in records if styles[r.id] == style)))
            for style in STYLES
        )
    return Result(records, measures, distances)


def _play(inputs: Inputs, genes: Genes, workers: int | None) -> tuple[Record, ...]:
    cards = plan(sim.PUBLISHED, genes)
    decks = {deck.id: deck.cards for deck in inputs.decks}
    pairs = [sim.Pairing(decks[p.deck_a], decks[p.deck_b], p.first, p.match_seed) for p in inputs.pairings]
    results = sim.play_matches(cards, pairs, workers)
    wins = Counter()
    matches = Counter()
    for pair, (winner, _) in zip(inputs.pairings, results, strict=True):
        ids = (pair.deck_a, pair.deck_b)
        wins[ids[winner]] += 1
        matches.update(ids)
    return tuple(Record(i, wins[i], matches[i]) for i in sorted(decks))


def score(thrive: Thrive, result: Result, baseline: Result, style: str | None = None) -> Score:
    """Use the same deck scope on both sides of the distance ratio (R-M0-06)."""
    normalized = []
    total = weight = 0.0
    for direction, lines in (("less", thrive.less), ("more", thrive.more)):
        for index, line in enumerate(lines):
            value = getattr(result.measures, line.measure)
            base = getattr(baseline.measures, line.measure)
            if line.measure == "distance_from_50pct_win_rate":
                location = f"thrive.{direction}[{index}] {line.measure}"
                for name, scoped in baseline.distances:
                    if (base == 0) != (scoped == 0):
                        raise ValueError(f"{location} inconsistent zero baseline for style {name}")
                if style is not None:
                    value = dict(result.distances)[style]
                    base = dict(baseline.distances)[style]
                if base == 0 and line.scale is None:
                    raise UndefinedScore(f"{location} requires scale for zero baseline")
                if base != 0 and line.scale is not None:
                    raise ValueError(f"{location} forbids scale for nonzero baseline")
            n = value / base if base else 1.0 + value / line.scale
            normalized.append(n)
            gain = 1.0 - n if direction == "less" else n - 1.0
            weight = add_weight(weight, line.weight, direction, index)
            total += line.weight * gain
    if weight <= 0.0:
        raise ValueError("thrive requires positive total weight")
    return Score(tuple(normalized), total / weight)


@dataclass(frozen=True)
class PromotionResult:
    verdict: str
    lower: float | None
    whole: float | None


def _verdict(scores: list[float], whole: float, minimum: float) -> PromotionResult:
    # A NaN can leave even finite values out of order after sorting.
    limit = float("inf")
    if not all(-limit < value < limit for value in scores):
        return PromotionResult("undefined", None, whole)
    scores.sort()
    lower = scores[TEST_INDEX]
    return PromotionResult("pass" if lower > minimum else "fail", lower, whole)


def bootstrap(
    inputs: Inputs, thrive: Thrive, baseline: Result, candidate: Result, project_seed: int, *, minimum: float = MIN_GAIN
) -> PromotionResult:
    """R-M0-07. Keep the two records together through selection, including duplicate draws."""
    original = {r.id: r for r in baseline.records}
    proposed = {r.id: r for r in candidate.records}
    decks = sorted(inputs.decks, key=lambda d: d.id)
    groups = []
    for style in STYLES:
        pairs = [(original[d.id], proposed[d.id]) for d in decks if d.style == style]
        groups.append(pairs)
    stream = Stream(promotion_key(project_seed))
    changes = candidate.measures.changes_from_current_cards
    scores = []
    whole = None
    try:
        whole = score(thrive, candidate, baseline).value
        if not -float("inf") < whole < float("inf"):
            return PromotionResult("undefined", None, None)
        for _ in range(RESAMPLES):
            draw = [group[stream.below(len(group))] for group in groups for _ in group]
            before, after = zip(*draw, strict=True)
            drawn_baseline = _aggregate(inputs, before, 0)
            drawn_candidate = _aggregate(inputs, after, changes)
            scores.append(score(thrive, drawn_candidate, drawn_baseline).value)
    except UndefinedScore:
        return PromotionResult("undefined", None, whole)
    return _verdict(scores, whole, minimum)


@dataclass(frozen=True)
class Baseline:
    inputs: Inputs
    thrive: Thrive
    genes: Genes
    result: Result

    def evaluate(self, genes: Genes, workers: int | None = None) -> Result | None:
        """Check must lines before planning and drop planning failures before play (INV-3)."""
        if _failed_gate(self.thrive, genes, self.genes):
            return None
        if genes == self.genes:
            return self.result
        try:
            records = _play(self.inputs, genes, workers)
        except PlanError:
            return None
        return _aggregate(self.inputs, records, changes_from_current_cards(genes, self.genes))

    def score(self, result: Result, style: str | None = None) -> Score:
        return score(self.thrive, result, self.result, style)


def baseline_genes(setup: Setup, genes: Genes | None = None) -> Genes:
    if genes is None:
        genes = load_baseline(Path(setup.thrive.baseline), setup.seed.genes)
    failed = _failed_gate(setup.thrive, genes, genes)
    if failed:
        raise ValueError(f"baseline failed must check {failed}")
    return genes


def cache_identity(inputs: Inputs, genes: Genes) -> dict:
    cards = tomli_w.dumps({"cards": [asdict(c) for c in sim.PUBLISHED]}).encode()
    return {
        "version": 1,
        "simulator_version": 1,
        "scoring_version": 1,
        "set": inputs.name,
        "set_hash": inputs.set_hash,
        "cards_hash": sha256(cards).hexdigest(),
        "genes_hash": genome_hash(genes).hex(),
    }


def cache_name(identity: dict) -> str:
    return sha256(tomli_w.dumps(identity).encode()).hexdigest() + ".toml"


def _encode(identity: dict, result: Result) -> bytes:
    measures = result.measures
    data = {
        **identity,
        "records": [asdict(r) for r in result.records],
        "measures": {
            "distance_from_50pct_win_rate": measures.distance_from_50pct_win_rate.hex(),
            "changes_from_current_cards": measures.changes_from_current_cards,
            "decks_played": measures.decks_played.hex(),
        },
    }
    if result.distances:
        data["distances"] = {style: value.hex() for style, value in result.distances}
    payload = tomli_w.dumps(data).encode()
    return f'checksum = "{sha256(payload).hexdigest()}"\n'.encode() + payload


def _decode(raw: bytes, identity: dict, inputs: Inputs) -> Result:
    try:
        data = tomllib.loads(raw.decode())
        records = tuple(Record(**row) for row in data["records"])
        if any(type(n) is not int for r in records for n in (r.id, r.wins, r.matches)):
            raise ValueError("expected integer deck records")
        counts = Counter(i for p in inputs.pairings for i in (p.deck_a, p.deck_b))
        if [(r.id, r.matches) for r in records] != [(i, counts[i]) for i in sorted(d.id for d in inputs.decks)]:
            raise ValueError("deck schedule mismatch")
        if sum(r.wins for r in records) != len(inputs.pairings):
            raise ValueError("win count mismatch")
        expected = _aggregate(inputs, records, 0)
        if raw != _encode(identity, expected):
            raise ValueError("identity, checksum or measures mismatch")
        saved = data["measures"]
        measures = Measures(
            float.fromhex(saved["distance_from_50pct_win_rate"]),
            saved["changes_from_current_cards"],
            float.fromhex(saved["decks_played"]),
        )
        distances = tuple((s, float.fromhex(data["distances"][s])) for s, _ in expected.distances)
        return Result(records, measures, distances)
    except (KeyError, TypeError, ValueError, OverflowError) as error:
        raise ValueError(f"invalid baseline cache: {error}") from error


def prepare_baseline(
    inputs: Inputs, thrive: Thrive, genes: Genes, identity: dict, raw: bytes | None, workers: int | None
) -> Baseline:
    try:
        if raw is None:
            result = _aggregate(inputs, _play(inputs, genes, workers), 0)
        else:
            # Cached matches do not exempt the baseline from the planning gate.
            plan(sim.PUBLISHED, genes)
            result = _decode(raw, identity, inputs)
    except PlanError as error:
        raise ValueError(f"baseline failed planning gate: {error}") from error
    baseline = Baseline(inputs, thrive, genes, result)
    baseline.score(result)
    return baseline


def _train_cache_path(path: Path) -> Path:
    train_safe_path(path.parent)
    resolved = train_safe_path(path)
    if path.parent.is_symlink() or path.is_symlink():
        raise PermissionError("train baseline directory and cache file must not be symlinks")
    return resolved


def save_baseline(path: Path, identity: dict, result: Result) -> None:
    payload = _encode(identity, result)
    train = identity["set"] == "train"
    if train:
        _train_cache_path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=path.parent) as tmp:
        target = Path(tmp) / path.name
        target.write_bytes(payload)
        target.replace(_train_cache_path(path) if train else path)


def train_baseline(setup: Setup, workers: int | None = None, *, genes: Genes | None = None) -> Baseline:
    directory = Path("data/train")
    genes = baseline_genes(setup, genes)
    inputs = load_train(directory)
    identity = cache_identity(inputs, genes)
    path = directory / "baseline" / cache_name(identity)
    try:
        raw = read_guarded_bytes(_train_cache_path(path))
    except FileNotFoundError:
        raw = None
    baseline = prepare_baseline(inputs, setup.thrive, genes, identity, raw, workers)
    if raw is None:
        save_baseline(path, identity, baseline.result)
    return baseline
