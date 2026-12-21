"""Canonical format 1 fossils and immutable publication (R-M0-08, D-53, RFC 0001)."""

import fcntl
import os
import re
import tomllib
from collections.abc import Mapping
from contextlib import suppress
from dataclasses import asdict, dataclass, replace
from hashlib import sha256
from importlib.metadata import version
from pathlib import Path
from tempfile import TemporaryDirectory

import tomli_w

from . import __version__, config, inputs, judge, search
from .inputs import STYLES
from .streams import genome_hash, season_seed


@dataclass(frozen=True)
class Versions:
    sporo0: str
    ribs: str
    numpy: str
    tomli_w: str


@dataclass(frozen=True)
class Train:
    result: judge.Result
    overall: judge.Score
    styles: tuple[judge.Score, ...]


@dataclass(frozen=True)
class Promotion:
    resamples: int
    index: int
    minimum_gain: float
    lower: float
    whole: float
    verdict: str


@dataclass(frozen=True)
class Fossil:
    identity: search.RunIdentity
    baseline_genome_hash: str
    birth: search.Birth
    promotion_hash: str
    versions: Versions
    genes: judge.Genes
    winner: Train
    baseline: Train
    promotion: Promotion

    @property
    def id(self) -> str:
        key = bytes.fromhex(self.identity.run_id + self.promotion_hash) + genome_hash(self.genes)
        return "sporo0-" + sha256(b"sporo0/fossil/v1\0" + key).hexdigest()


def _train(evaluation: search.Evaluation) -> Train:
    return Train(evaluation.result, evaluation.overall, evaluation.styles)


def _versions() -> Versions:
    return Versions(__version__, version("ribs"), version("numpy"), version("tomli-w"))


def from_run(run: search.SearchResult, row: Mapping) -> Fossil:
    """Use only the retained search snapshot and the validated passing log row."""
    winner = run.proposal.evaluation
    if row["run_id"] != run.identity.run_id or row["genome_hash"] != winner.digest.hex():
        raise ValueError("promotion row does not match proposal")
    return Fossil(
        run.identity,
        run.baseline.digest.hex(),
        run.proposal.birth,
        row["promotion_hash"],
        _versions(),
        winner.genes,
        _train(winner),
        _train(run.baseline),
        _promotion(row),
    )


def _score_table(score: judge.Score) -> dict:
    return {"score": score.value.hex(), "normalized": [x.hex() for x in score.normalized]}


def _train_table(train: Train) -> dict:
    result = train.result
    measures = result.measures
    table = {
        "distance_from_50pct_win_rate": measures.distance_from_50pct_win_rate.hex(),
        "changes_from_current_cards": measures.changes_from_current_cards,
        "decks_played": measures.decks_played.hex(),
        "wins": [r.wins for r in result.records],
        "matches": [r.matches for r in result.records],
        "overall": _score_table(train.overall),
    }
    distances = dict(result.distances)
    for style, score in zip(STYLES, train.styles, strict=True):
        table[style] = {"distance_from_50pct_win_rate": distances[style].hex(), **_score_table(score)}
    return table


def encode(fossil: Fossil) -> bytes:
    """Format 1 fixes table and key order independently of the search and log layouts."""
    run, birth, test = fossil.identity, fossil.birth, fossil.promotion
    return tomli_w.dumps(
        {
            "fossil": {
                "format": 1,
                "id": fossil.id,
                "run_id": run.run_id,
                "genome_hash": genome_hash(fossil.genes).hex(),
                "baseline_genome_hash": fossil.baseline_genome_hash,
            },
            "run": {
                "project_seed": str(run.project_seed),
                "seasons": run.seasons,
                "population": run.population,
                "format_version": run.format_version,
                "search_version": run.search_version,
                "simulator_version": run.simulator_version,
                "scoring_version": run.scoring_version,
            },
            "birth": {
                "season": birth.season_no,
                "season_seed": birth.season_seed.hex(),
                "niche": birth.niche,
                "child": birth.child_no,
                "kind": birth.kind,
                "parents": [h.hex() for h in birth.parents],
            },
            "inputs": {
                "setup_hash": run.setup_hash,
                "baseline_hash": run.baseline_hash,
                "cards_hash": run.cards_hash,
                "train_hash": run.train_hash,
                "promotion_hash": fossil.promotion_hash,
            },
            "versions": asdict(fossil.versions),
            "genes": {
                "values": search._flatten(fossil.genes),
                "parent_values": [search._flatten(parent) for parent in birth.parent_values],
            },
            "train": {"winner": _train_table(fossil.winner), "baseline": _train_table(fossil.baseline)},
            "promotion": {
                "resamples": test.resamples,
                "index": test.index,
                "minimum_gain": test.minimum_gain.hex(),
                "lower": test.lower.hex(),
                "whole": test.whole.hex(),
                "verdict": test.verdict,
            },
        }
    ).encode()


def _integer(value: int) -> int:
    if type(value) is not int:
        raise ValueError("expected integer")
    return value


def _digest(value: str) -> str:
    if not re.fullmatch("[0-9a-f]{64}", value):
        raise ValueError("invalid digest")
    return value


def _number(value: str) -> float:
    number = float.fromhex(value)
    if not -float("inf") < number < float("inf") or number.hex() != value:
        raise ValueError("invalid hexadecimal float")
    return number


def _array(values: list) -> list:
    if not isinstance(values, list):
        raise ValueError("expected array")
    return values


def _run(table: dict, inputs: dict) -> search.RunIdentity:
    seed = table["project_seed"]
    if not re.fullmatch("0|[1-9][0-9]{0,19}", seed) or int(seed) >= 1 << 64:
        raise ValueError("invalid project seed")
    config.check_counts(_integer(table["seasons"]), _integer(table["population"]))
    for field in ("format_version", "search_version", "simulator_version", "scoring_version"):
        if _integer(table[field]) < 1:
            raise ValueError(field)
    return search.RunIdentity(
        **{**table, "project_seed": int(seed)},
        **{key: _digest(inputs[key]) for key in ("setup_hash", "baseline_hash", "cards_hash", "train_hash")},
    )


def _genes(values: list) -> judge.Genes:
    if len(_array(values)) != 348:
        raise ValueError("expected 348 gene values")
    genes = search._triples(values)
    for card in genes:
        for name, (low, high) in config._GENE_BOUNDS.items():
            if not low <= _integer(getattr(card, name)) <= high:
                raise ValueError(f"invalid {name} gene")
    return genes


def _birth(table: dict, parents: list, run: search.RunIdentity, baseline: str, digest: str) -> search.Birth:
    season, child = _integer(table["season"]), _integer(table["child"])
    if not 0 <= season < run.seasons or not 0 <= child < run.population or table["niche"] not in STYLES:
        raise ValueError("invalid birth slot")
    hashes = tuple(bytes.fromhex(_digest(h)) for h in _array(table["parents"]))
    if season == child == 0:
        valid = table["kind"] == "baseline" and not hashes and digest == baseline
    elif season == 0 or child >= run.population - 2:
        valid = table["kind"] == "fresh" and hashes == (bytes.fromhex(baseline),)
    else:
        valid = table["kind"] == "bred" and len(hashes) == 2
    if not valid:
        raise ValueError("invalid birth ancestry")
    # Re-encoding checks the derived seed against the stored one.
    return search.Birth(
        season,
        season_seed(run.project_seed, season),
        table["niche"],
        child,
        table["kind"],
        hashes,
        tuple(_genes(values) for values in _array(parents)),
    )


def _score(table: dict, width: int, baseline: bool) -> judge.Score:
    lines = tuple(_number(x) for x in _array(table["normalized"]))
    value = _number(table["score"])
    if not lines or len(lines) != width or any(x < 0 for x in lines):
        raise ValueError("invalid normalized lines")
    if baseline and (value != 0 or any(x != 1 for x in lines)):
        raise ValueError("invalid baseline score")
    return judge.Score(lines, value)


def _read_train(table: dict, width: int, baseline: bool) -> Train:
    pairs = zip(_array(table["wins"]), _array(table["matches"]), strict=True)
    records = tuple(judge.Record(i, _integer(w), _integer(m)) for i, (w, m) in enumerate(pairs))
    size, remainder = divmod(len(records), len(STYLES))
    if not size or remainder or any(r.matches != records[0].matches for r in records):
        raise ValueError("invalid train schedule")
    wins = 0
    for record in records:
        wins += record.wins
    if 2 * wins != len(records) * records[0].matches:
        raise ValueError("invalid train win count")
    changes = _integer(table["changes_from_current_cards"])
    if not 0 <= changes <= 40 * 35 or (baseline and changes):
        raise ValueError("invalid change count")
    # Recover redundant measures from the records. Canonical comparison checks every stored float bit.
    measures = judge.Measures(judge.distance_from_50pct_win_rate(records), changes, judge.decks_played(records))
    distances = tuple(
        (style, judge.distance_from_50pct_win_rate(records[i * size : (i + 1) * size]))
        for i, style in enumerate(STYLES)
    )
    result = judge.Result(records, measures, distances)
    return Train(
        result,
        _score(table["overall"], width, baseline),
        tuple(_score(table[style], width, baseline) for style in STYLES),
    )


def _promotion(table: Mapping) -> Promotion:
    test = Promotion(
        _integer(table["resamples"]),
        _integer(table["index"]),
        _number(table["minimum_gain"]),
        _number(table["lower"]),
        _number(table["whole"]),
        table["verdict"],
    )
    if (test.resamples, test.index, test.minimum_gain) != (judge.RESAMPLES, judge.TEST_INDEX, judge.MIN_GAIN):
        raise ValueError("invalid promotion settings")
    if test.verdict != "pass" or test.lower <= test.minimum_gain:
        raise ValueError("expected passing promotion")
    return test


def _decode(raw: bytes) -> Fossil:
    data = tomllib.loads(raw.decode())
    header = data.get("fossil")
    if not isinstance(header, dict) or "format" not in header:
        raise ValueError("missing fossil format")
    fmt = header["format"]
    if type(fmt) is not int or fmt != 1:
        raise ValueError(f"unsupported fossil format {fmt!r}")
    run = _run(data["run"], data["inputs"])
    versions = Versions(**data["versions"])
    if any(not re.fullmatch(r"[0-9]+(?:\.[0-9]+)*", v) for v in asdict(versions).values()):
        raise ValueError("invalid runtime version")
    genes = _genes(data["genes"]["values"])
    baseline = _digest(header["baseline_genome_hash"])
    digest = genome_hash(genes)
    birth = _birth(data["birth"], data["genes"]["parent_values"], run, baseline, digest.hex())
    width = len(_array(data["train"]["winner"]["overall"]["normalized"]))
    winner = _read_train(data["train"]["winner"], width, False)
    original = _read_train(data["train"]["baseline"], width, True)
    snapshots = dict(zip(birth.parents, birth.parent_values, strict=True))
    snapshots[digest] = genes
    baseline_genes = snapshots.get(bytes.fromhex(baseline))
    if baseline_genes is not None:
        changes = judge.changes_from_current_cards(genes, baseline_genes)
        if changes != winner.result.measures.changes_from_current_cards:
            raise ValueError("change count differs from stored genes")
    if tuple(r.matches for r in winner.result.records) != tuple(r.matches for r in original.result.records):
        raise ValueError("train schedules differ")
    fossil = Fossil(
        run,
        baseline,
        birth,
        _digest(data["inputs"]["promotion_hash"]),
        versions,
        genes,
        winner,
        original,
        _promotion(data["promotion"]),
    )
    if encode(fossil) != raw:
        raise ValueError("noncanonical fossil or inconsistent derived fields")
    return fossil


def read(path: Path) -> Fossil:
    """Read a copy independently of its filename and of any surviving run files."""
    try:
        return _decode(config.read_guarded_bytes(config.train_safe_path(path)))
    except (ValueError, KeyError, TypeError, OverflowError, RuntimeError) as error:
        raise ValueError(f"{path}: {error}") from error


def publish(fossil: Fossil) -> Path:
    raw = encode(fossil)
    if _decode(raw) != fossil:
        raise ValueError("invalid fossil record")
    path = Path("fossils") / f"{fossil.id}.toml"
    config.train_safe_path(path)
    path.parent.mkdir(exist_ok=True)
    directory = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        # A second publisher must see the final link only after temporary link cleanup.
        fcntl.flock(directory, fcntl.LOCK_EX)
        if not path.exists():
            with TemporaryDirectory(dir=path.parent) as tmp:
                target = Path(tmp) / path.name
                target.write_bytes(raw)
                with suppress(FileExistsError):
                    path.hardlink_to(target)
                    return path
        # A racing creator may have installed a symlink after the path check (INV-2).
        if config.read_guarded_bytes(path) != raw:
            raise ValueError(f"conflicting fossil {path}")
        return path
    finally:
        os.close(directory)


def replay(path: Path, setup: Path = Path("examples/cardgame.toml"), workers: int | None = None) -> Fossil:
    """Reproduce the logged pass from its genes without searching, appending or publishing (AC-M0-12)."""
    if workers is not None and workers < 1:
        raise ValueError("workers must be positive")
    record = read(path)
    run = record.identity
    snapshot = config.load_setup_snapshot(setup)
    if snapshot.setup_hash != run.setup_hash or snapshot.baseline_hash != run.baseline_hash:
        raise ValueError("setup or baseline differs from fossil")
    if genome_hash(snapshot.baseline).hex() != record.baseline_genome_hash:
        raise ValueError("baseline genes differ from fossil")
    effective = replace(
        snapshot.setup,
        run=replace(snapshot.setup.run, seasons=run.seasons),
        thrive=replace(snapshot.setup.thrive, population=run.population),
    )
    train = inputs.load_train(Path("data/train"))
    genes = judge.baseline_genes(effective, snapshot.baseline)
    cache = judge.cache_identity(train, genes)
    if search.run_identity(snapshot, effective, cache) != run:
        raise ValueError("train, cards or run identity differs from fossil")
    for genome in (record.genes, *record.birth.parent_values):
        for gene in effective.seed.genes:
            if any(not gene.min <= getattr(card, gene.name) <= gene.max for card in genome):
                raise ValueError(f"fossil gene outside setup bounds: {gene.name}")
    baseline = judge.prepare_baseline(train, effective.thrive, genes, cache, None, workers)
    result = baseline.evaluate(record.genes, workers)
    if result is None:
        raise ValueError("fossil failed a must check or planning gate")
    original = search._scored(baseline, genes, genome_hash(genes), baseline.result)
    winner = search._scored(baseline, record.genes, genome_hash(record.genes), result)
    rebuilt = replace(record, baseline=_train(original), winner=_train(winner))
    if encode(rebuilt) != encode(record):
        raise ValueError("train results differ from fossil")
    from . import promotion

    candidate = promotion.Candidate(run, train, effective.thrive, genes, record.genes)
    logged = promotion.replay(candidate, record.promotion_hash, workers)
    if encode(replace(rebuilt, promotion=_promotion(logged.row))) != encode(record):
        raise ValueError("promotion results differ from fossil")
    return record
