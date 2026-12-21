"""Seasons, breed and mutate, with one pyribs archive per niche.

`season_seed = hash(project_seed, season_no)`; every random choice comes from a stream made from the season seed, the
niche and the child number (R-M0-06, R-DET-02). The search reads only `data/train/` (INV-2).
"""

from dataclasses import asdict, dataclass, replace
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory

import tomli_w
from ribs.archives import GridArchive

from .config import Gene, Setup, SetupSnapshot, Thrive, Values, check_counts, load_setup_snapshot, train_safe_path
from .inputs import STYLES, Inputs
from .judge import Baseline, Genes, Result, Score, cache_identity, train_baseline
from .streams import Stream, genome_hash, season_seed, stream_key


@dataclass(frozen=True)
class Birth:
    season_no: int
    season_seed: bytes
    niche: str
    child_no: int
    kind: str
    parents: tuple[bytes, ...]
    parent_values: tuple[Genes, ...]

    def __post_init__(self) -> None:
        if tuple(genome_hash(genes) for genes in self.parent_values) != self.parents:
            raise ValueError("parent genes do not match birth hashes")


def _parent_pool(ranked: tuple[Genes, ...], parents_top_pct: int) -> tuple[Genes, ...]:
    """Freeze the eligible prefix of the niche's ranked genomes (D-51)."""
    m = len(ranked)
    return ranked[: min(m, max(2, (m * parents_top_pct + 99) // 100))]


def _parents(pool: tuple[Genes, ...], draws: Stream) -> tuple[Genes, Genes]:
    k = len(pool)
    if k == 1:
        return pool[0], pool[0]
    a = draws.below(k)
    if k == 2:
        b = 1 - a
    else:
        b = draws.below(k - 1)
        b += int(b >= a)
    return pool[a], pool[b]


def _mix(parents: tuple[Genes, Genes], draws: Stream) -> Genes:
    return tuple(pair[draws.below(2)] for pair in zip(*parents, strict=True))


def _flatten(genes: Genes) -> list[int]:
    return [v for card in genes for v in (card.cost, card.attack, card.defense)]


def _triples(values: list[int]) -> Genes:
    return tuple(Values(*values[i : i + 3]) for i in range(0, len(values), 3))


def _mutate(genes: Genes, bounds: tuple[Gene, ...], pct: int, draws: Stream) -> Genes:
    by_name = {gene.name: gene for gene in bounds}
    limits = (by_name["cost"], by_name["attack"], by_name["defense"])
    values = _flatten(genes)

    def step(index: int) -> None:
        gene = limits[index % 3]
        delta = 2 * draws.below(2) - 1
        if not gene.min <= values[index] + delta <= gene.max:
            delta = -delta
        values[index] += delta

    changed = False
    for index in range(len(values)):
        if draws.below(100) < pct:
            step(index)
            changed = True
    if not changed:
        step(draws.below(len(values)))
    return _triples(values)


def _child(
    setup: Setup, baseline: Genes, pool: tuple[Genes, ...], season_no: int, seed: bytes, niche: str, child_no: int
) -> tuple[Genes, Birth]:
    def stream(purpose: str) -> Stream:
        return Stream(stream_key(seed, purpose, niche, child_no))

    if season_no == 0 and child_no == 0:
        return baseline, Birth(season_no, seed, niche, child_no, "baseline", (), ())
    if season_no == 0 or child_no >= setup.thrive.population - 2:
        kind = "fresh"
        source = baseline
        parent_values = (baseline,)
        draws = stream("fresh")
    else:
        kind = "bred"
        parent_values = _parents(pool, stream("parents"))
        source = _mix(parent_values, stream("mix"))
        draws = stream("mutate")
    genes = _mutate(source, setup.seed.genes, setup.breed.mutate_pct, draws)
    parents = tuple(genome_hash(parent) for parent in parent_values)
    return genes, Birth(season_no, seed, niche, child_no, kind, parents, parent_values)


@dataclass(frozen=True)
class Evaluation:
    genes: Genes
    digest: bytes
    changed: int
    result: Result
    overall: Score
    styles: tuple[Score, ...]


@dataclass(frozen=True)
class Elite:
    evaluation: Evaluation
    birth: Birth

    @property
    def cell(self) -> int:
        return min(self.evaluation.changed // 4, 9)

    @property
    def score(self) -> Score:
        return self.evaluation.styles[STYLES.index(self.birth.niche)]


def _scored(baseline: Baseline, genes: Genes, digest: bytes, result: Result) -> Evaluation:
    # The archive counts creatures, while the score penalizes individual gene steps.
    changed = sum(a != b for a, b in zip(genes, baseline.genes, strict=True))
    overall = baseline.score(result)
    styles = tuple(baseline.score(result, style) for style in STYLES)
    for score in (overall, *styles):
        if not all(-float("inf") < x < float("inf") for x in (score.value, *score.normalized)):
            raise ValueError("non-finite train score")
    return Evaluation(genes, digest, changed, result, overall, styles)


def _rank(elite: Elite) -> tuple[float, bytes]:
    return -elite.score.value, elite.evaluation.digest


class _Archive:
    def __init__(self, seed: int) -> None:
        self.grid = GridArchive(
            solution_dim=348,
            dims=[10],
            ranges=[(0, 40)],
            solution_dtype="int32",
            objective_dtype="float64",
            measures_dtype="float64",
            seed=seed,
        )
        self.metadata: dict[bytes, Elite] = {}

    def elites(self) -> tuple[Elite, ...]:
        result = []
        for row in self.grid:
            genes = _triples(row["solution"].tolist())
            elite = self.metadata[genome_hash(genes)]
            if (
                row["index"] != elite.cell
                or row["objective"] != elite.score.value
                or row["measures"][0] != elite.evaluation.changed
            ):
                raise RuntimeError("archive row differs from selected elite")
            result.append(elite)
        return tuple(sorted(result, key=lambda e: e.cell))

    def update(self, incumbents: tuple[Elite, ...], offers: list[Elite]) -> None:
        # pyribs rejects equal objectives. Resolve ties here, keeping the first birth on exact repeats.
        winners = {elite.cell: elite for elite in incumbents}
        for elite in offers:
            current = winners.get(elite.cell)
            if current is None or _rank(elite) < _rank(current):
                winners[elite.cell] = elite

        self.grid.clear()
        self.metadata.clear()
        for cell in sorted(winners):
            elite = winners[cell]
            evaluation = elite.evaluation
            info = self.grid.add_single(_flatten(evaluation.genes), elite.score.value, [evaluation.changed])
            if not info["status"] or self.grid.index_of_single([evaluation.changed]) != cell:
                raise RuntimeError(f"archive failed to store cell {cell}")
            self.metadata[evaluation.digest] = elite


def _proposal(elites: tuple[Elite, ...]) -> Elite:
    return min(
        elites,
        key=lambda e: (
            -e.evaluation.overall.value,
            e.evaluation.digest,
            e.birth.season_no,
            STYLES.index(e.birth.niche),
            e.birth.child_no,
        ),
    )


def _seasons(setup: Setup, baseline: Baseline, workers: int | None) -> tuple[Evaluation, tuple[Elite, ...]]:
    digest = genome_hash(baseline.genes)
    original = _scored(baseline, baseline.genes, digest, baseline.result)
    memo: dict[bytes, Evaluation | None] = {digest: original}
    archive_seed = int.from_bytes(season_seed(setup.run.project_seed, 0), "big")
    archives = {style: _Archive(archive_seed) for style in STYLES}

    for season in range(setup.run.seasons):
        seed = season_seed(setup.run.project_seed, season)
        snapshots = {style: archives[style].elites() for style in STYLES}
        pools = {}
        for style in STYLES:
            ranked = tuple(e.evaluation.genes for e in sorted(snapshots[style], key=_rank))
            pools[style] = _parent_pool(ranked, setup.breed.parents_top_pct)
        children = [
            _child(setup, baseline.genes, pools[style], season, seed, style, number)
            for style in STYLES
            for number in range(setup.thrive.population)
        ]

        offers: dict[str, list[Elite]] = {style: [] for style in STYLES}
        for genes, birth in children:
            digest = genome_hash(genes)
            if digest not in memo:
                result = baseline.evaluate(genes, workers)
                memo[digest] = None if result is None else _scored(baseline, genes, digest, result)
            evaluation = memo[digest]
            if evaluation is not None:
                offers[birth.niche].append(Elite(evaluation, birth))
        for style in STYLES:
            archives[style].update(snapshots[style], offers[style])

    return original, tuple(elite for style in STYLES for elite in archives[style].elites())


@dataclass(frozen=True)
class RunIdentity:
    format_version: int
    search_version: int
    simulator_version: int
    scoring_version: int
    setup_hash: str
    baseline_hash: str
    cards_hash: str
    train_hash: str
    project_seed: int
    seasons: int
    population: int

    @property
    def run_id(self) -> str:
        return sha256(tomli_w.dumps(asdict(self)).encode()).hexdigest()


@dataclass(frozen=True)
class SearchResult:
    identity: RunIdentity
    baseline: Evaluation
    elites: tuple[Elite, ...]
    proposal: Elite
    thrive: Thrive
    train: Inputs


def run_identity(snapshot: SetupSnapshot, setup: Setup, cache: dict) -> RunIdentity:
    """D-52: bind the original file hashes and effective settings for search and replay."""
    return RunIdentity(
        format_version=1,
        search_version=1,
        simulator_version=cache["simulator_version"],
        scoring_version=cache["scoring_version"],
        setup_hash=snapshot.setup_hash,
        baseline_hash=snapshot.baseline_hash,
        cards_hash=cache["cards_hash"],
        train_hash=cache["set_hash"],
        project_seed=setup.run.project_seed,
        seasons=setup.run.seasons,
        population=setup.thrive.population,
    )


def run_search(
    path: Path, workers: int | None = None, seasons: int | None = None, population: int | None = None
) -> SearchResult:
    """Run fast mode on the full train schedule, with overrides included in the search identity."""
    if workers is not None and workers < 1:
        raise ValueError("workers must be positive")
    snapshot = load_setup_snapshot(path)
    setup = snapshot.setup
    if seasons is not None:
        setup = replace(setup, run=replace(setup.run, seasons=seasons))
    if population is not None:
        setup = replace(setup, thrive=replace(setup.thrive, population=population))
    check_counts(setup.run.seasons, setup.thrive.population)
    baseline = train_baseline(setup, workers, genes=snapshot.baseline)
    cache = cache_identity(baseline.inputs, baseline.genes)
    identity = run_identity(snapshot, setup, cache)
    original, elites = _seasons(setup, baseline, workers)
    return SearchResult(identity, original, elites, _proposal(elites), setup.thrive, baseline.inputs)


def _scores(score: Score) -> dict:
    return {"score": score.value.hex(), "normalized": [v.hex() for v in score.normalized]}


def _reference(elite: Elite) -> dict:
    return {
        "niche": elite.birth.niche,
        "cell": elite.cell,
        "genome_hash": elite.evaluation.digest.hex(),
        "season": elite.birth.season_no,
        "season_seed": elite.birth.season_seed.hex(),
        "child": elite.birth.child_no,
    }


def _archive_bytes(result: SearchResult) -> bytes:
    baseline = result.baseline
    cells = []
    for elite in result.elites:
        evaluation = elite.evaluation
        cells.append(
            {
                **_reference(elite),
                "kind": elite.birth.kind,
                "parents": [parent.hex() for parent in elite.birth.parents],
                "changed": evaluation.changed,
                "genes": _flatten(evaluation.genes),
                "niche_score": _scores(elite.score),
                "overall": _scores(evaluation.overall),
            }
        )
    archive = {
        "run": {**asdict(result.identity), "run_id": result.identity.run_id},
        "baseline": {
            "genome_hash": baseline.digest.hex(),
            "overall": _scores(baseline.overall),
            "niches": {s: _scores(score) for s, score in zip(STYLES, baseline.styles, strict=True)},
        },
        "cells": cells,
        "proposal": {**_reference(result.proposal), "overall_score": result.proposal.evaluation.overall.value.hex()},
    }
    return tomli_w.dumps(archive).encode()


def save_archive(result: SearchResult) -> Path:
    """Publish a complete canonical archive, even on a repeat of the same run (R-M0-13)."""
    path = Path("runs") / result.identity.run_id / "archive.toml"
    directory = train_safe_path(path.parent)
    payload = _archive_bytes(result)
    directory.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=directory) as tmp:
        target = Path(tmp) / path.name
        target.write_bytes(payload)
        target.replace(directory / path.name)
    return path
