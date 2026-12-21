"""Search draw and birth checks (R-M0-06, R-M0-16, D-51)."""

import json
import os
import subprocess
import sys
import tomllib
from dataclasses import replace
from hashlib import sha256
from pathlib import Path
from shutil import copyfile
from unittest.mock import Mock, call

import pytest
import tomli_w

from sporo0 import cli, judge, search, sim
from sporo0.body import PlanError
from sporo0.config import Values, load_setup
from sporo0.inputs import STYLES, Deck, Inputs, Pairing, load_train
from sporo0.judge import Baseline, Record, Score
from sporo0.streams import genome_hash, season_seed


@pytest.fixture(scope="module")
def setup():
    original = load_setup(Path("examples/cardgame.toml"))
    return replace(original, thrive=replace(original.thrive, population=3), run=replace(original.run, seasons=2))


BASE = (Values(4, 5, 6),) * 116
POOL = tuple((Values(n, n + 1, n + 2),) * 116 for n in range(1, 11))


def child(setup, season, number, pool=()):
    seed = season_seed(42, season)
    first = search._child(setup, BASE, pool, season, seed, "combo", number)
    assert first == search._child(setup, BASE, pool, season, seed, "combo", number)
    return first


def test_search_baseline_without_draws(setup, monkeypatch):
    """R-M0-06: season zero starts with an unaltered, parentless baseline."""
    monkeypatch.setattr(search, "Stream", Mock(side_effect=AssertionError))
    genes, birth = child(setup, 0, 0)
    assert genes == BASE
    assert birth == search.Birth(0, season_seed(42, 0), "combo", 0, "baseline", (), ())


def test_search_fresh_vectors(setup):
    """R-M0-16: fixed complete children for both season-zero and later fresh births."""
    genes, birth = child(setup, 0, 1)
    expected = list(BASE)
    expected[22] = Values(4, 5, 5)
    expected[104] = Values(5, 5, 6)
    assert genes == tuple(expected)
    assert birth == search.Birth(0, season_seed(42, 0), "combo", 1, "fresh", (genome_hash(BASE),), (BASE,))

    genes, birth = child(setup, 1, 1, POOL)
    expected = list(BASE)
    expected[60] = Values(4, 5, 7)
    expected[90] = Values(4, 4, 6)
    assert genes == tuple(expected)
    assert birth == search.Birth(1, season_seed(42, 1), "combo", 1, "fresh", (genome_hash(BASE),), (BASE,))
    assert child(setup, 1, 2, POOL)[1].kind == "fresh"


def test_search_bred_vector(setup):
    """D-51: fixed ordered parents, all 116 mix draws and the immediate mutation."""
    genes, birth = child(setup, 1, 0, POOL[:4])
    mask = (
        "1111111011001100001011100101010010011101111110110110101111"
        "0110000000111011101111101111111111110101000110001111010110"
    )
    expected = [POOL[3 if bit == "0" else 2][0] for bit in mask]
    expected[68] = replace(expected[68], defense=expected[68].defense + 1)
    assert genes == tuple(expected)
    assert birth == search.Birth(
        1, season_seed(42, 1), "combo", 0, "bred", (genome_hash(POOL[3]), genome_hash(POOL[2])), (POOL[3], POOL[2])
    )


@pytest.mark.parametrize(("size", "pct", "eligible"), [(1, 20, 1), (10, 20, 2), (10, 21, 3), (10, 100, 10), (5, 1, 2)])
def test_search_parent_prefix(size, pct, eligible):
    """R-M0-06: round up and keep at least two when available."""
    assert search._parent_pool(POOL[:size], pct) == POOL[:eligible]


@pytest.mark.parametrize(
    ("size", "draws", "bounds", "indices"),
    [
        (1, [], [], (0, 0)),
        (2, [1], [2], (1, 0)),
        (4, [2, 2], [4, 3], (2, 3)),
        (4, [3, 0], [4, 3], (3, 0)),
    ],
)
def test_search_ordered_parents(size, draws, bounds, indices):
    """D-51: skip the first parent without retries or below(1)."""
    stream = Mock()
    stream.below.side_effect = draws
    assert search._parents(POOL[:size], stream) == tuple(POOL[i] for i in indices)
    assert stream.below.call_args_list == [call(bound) for bound in bounds]


def test_search_singleton_still_mixes(setup):
    """D-51: even an identical pair consumes one draw per triple and names both parents."""
    draws = Mock()
    draws.below.return_value = 0
    assert search._mix((BASE, BASE), draws) == BASE
    assert draws.below.call_args_list == [call(2)] * 116
    birth = child(setup, 1, 0, (BASE,))[1]
    assert birth.parents == (genome_hash(BASE),) * 2
    assert birth.parent_values == (BASE, BASE)


def test_search_parent_snapshots_match_hashes(setup):
    """D-53, AC-M0-12. Reject missing or transposed direct parents."""
    _, birth = child(setup, 1, 0, POOL[:4])
    for values in ((), (POOL[3],), (POOL[2], POOL[3])):
        with pytest.raises(ValueError, match="parent"):
            replace(birth, parent_values=values)


def test_search_reflect_without_redraw(setup):
    """D-51: preserve cost, attack, defense order even with reordered bounds."""
    stream = Mock()
    stream.below.side_effect = [99, 0, 99, 1, 99, 0] * 116
    genes = (Values(0, 12, 1),) * 116
    assert search._mutate(genes, setup.seed.genes[::-1], 100, stream) == (Values(1, 11, 2),) * 116
    assert stream.below.call_args_list == [call(100), call(2)] * 348


def test_search_forced_change(setup):
    """D-51: a zero mutation rate forces one step on the input genome."""
    setup = replace(setup, breed=replace(setup.breed, mutate_pct=0))
    genes, _ = child(setup, 0, 1)
    expected = list(BASE)
    expected[42] = Values(4, 4, 6)
    assert genes == tuple(expected)


@pytest.fixture
def baseline(setup, monkeypatch):
    decks = tuple(Deck(i, style, ()) for i, style in enumerate(STYLES))
    inputs = Inputs("train", 1, decks, ())
    records = tuple(Record(i, i + 6, 10) for i in range(3))
    monkeypatch.setattr(judge, "_play", Mock(return_value=records))
    return Baseline(inputs, setup.thrive, BASE, judge._aggregate(inputs, records, 0))


def changed(count, value=6):
    return (Values(value, 7, 6),) * count + BASE[count:]


def elite(baseline, count, value=6, number=1):
    genes = changed(count, value)
    evaluation = search._scored(baseline, genes, genome_hash(genes), baseline.result)
    return search.Elite(
        evaluation, search.Birth(0, season_seed(42, 0), "combo", number, "fresh", (genome_hash(BASE),), (BASE,))
    )


def test_archive_cells(baseline):
    """R-M0-06: recover the intended cells and exact scores from pyribs, including the upper endpoint."""
    for count, cell in [(0, 0), (3, 0), (4, 1), (39, 9), (40, 9)]:
        item = elite(baseline, count)
        archive = search._Archive(42)
        for _ in range(2):
            archive.update((), [item])
            assert archive.elites() == (item,)
            assert item.cell == cell
            assert archive.grid.index_of_single([count]) == cell


def test_archive_ties_and_repeats(baseline):
    """D-51: replace an equal score by smaller hash, keeping earliest birth and then incumbent."""
    small, large = sorted((elite(baseline, 4), elite(baseline, 4, 7)), key=lambda e: e.evaluation.digest)
    repeat = replace(small, birth=replace(small.birth, child_no=2))
    for _ in range(2):
        archive = search._Archive(42)
        archive.update((), [large])
        archive.update(archive.elites(), [small, repeat])
        assert archive.elites() == (small,)
        archive.update(archive.elites(), [repeat, large])
        assert archive.elites() == (small,)


def test_archive_proposal(baseline):
    """R-M0-06: an evicted overall winner is ineligible, and duplicate winners keep the oldest birth."""
    first = elite(baseline, 4)
    second = elite(baseline, 5)
    evicted = replace(
        first, evaluation=replace(first.evaluation, overall=Score((), 1.0), styles=(Score((), -1.0),) * 3)
    )
    older = replace(second, birth=replace(second.birth, niche="fast"))
    later = replace(second, birth=replace(second.birth, season_no=1, season_seed=season_seed(42, 1)))
    for _ in range(2):
        archive = search._Archive(42)
        archive.update((), [evicted, later])
        assert search._proposal(archive.elites()) == later
        assert search._proposal((later, older)) == older
        assert search._proposal((older, second)) == second
        assert search._proposal((first, second)) == min((first, second), key=lambda e: e.evaluation.digest)


def test_search_rejections_consume_slots(setup, baseline, monkeypatch):
    """AC-M0-07: mutation of every gene fails the gate before play without retry or offer."""
    setup = replace(setup, breed=replace(setup.breed, mutate_pct=100))
    births = Mock(wraps=search._child)
    monkeypatch.setattr(search, "_child", births)
    result = search._seasons(setup, baseline, 1)
    assert result == search._seasons(setup, baseline, 1)
    assert births.call_count == 2 * 2 * 3 * 3
    assert [e.birth.kind for e in result[1]] == ["baseline"] * 3
    judge._play.assert_not_called()


def test_search_plan_error_consumes_slot(setup, monkeypatch):
    """AC-M0-07, D-55: reject child one once across niches and still archive child two."""
    genes = judge.baseline_genes(setup)
    rejected = (Values(2, 2, 1), *genes[1:])
    valid = tuple(replace(g, cost=g.cost + 1) for g in genes[:4]) + genes[4:]
    decks = tuple(Deck(i, style, ()) for i, style in enumerate(STYLES))
    pairs = tuple(Pairing(a, b, 0, i) for i, (a, b) in enumerate(((0, 1), (0, 2), (1, 2), (1, 2))))
    inputs = Inputs("train", 1, decks, pairs)
    play = Mock(return_value=[(0, 1), (0, 1), (0, 1), (1, 1)])
    monkeypatch.setattr(sim, "play_matches", play)
    base = judge.prepare_baseline(inputs, setup.thrive, genes, judge.cache_identity(inputs, genes), None, 1)
    monkeypatch.setattr(search, "train_baseline", Mock(return_value=base))
    plan = judge.plan

    def selective(cards, genes):
        if genes == rejected:
            raise PlanError("cannot plan child one")
        return plan(cards, genes)

    planner = Mock(side_effect=selective)
    monkeypatch.setattr(judge, "plan", planner)
    archives = []
    for _ in range(2):
        mutate = Mock(side_effect=[rejected, valid] * len(STYLES))
        monkeypatch.setattr(search, "_mutate", mutate)
        planner.reset_mock()
        play.reset_mock()
        result = search.run_search(Path("examples/cardgame.toml"), 1, 1, 3)
        assert mutate.call_count == 2 * len(STYLES)
        assert planner.call_args_list == [call(sim.PUBLISHED, rejected), call(sim.PUBLISHED, valid)]
        play.assert_called_once()
        assert [(e.birth.niche, e.birth.child_no, e.evaluation.genes) for e in result.elites] == [
            (style, number, genome) for style in STYLES for number, genome in ((0, genes), (2, valid))
        ]
        archives.append(search._archive_bytes(result))
    assert archives[0] == archives[1]


def test_search_shared_memo(setup, baseline, monkeypatch):
    """INV-8: reuse both outcomes across niches and seasons, keeping per-niche offers and births."""
    original = search._child
    snapshots = []

    def generate(*args):
        _, birth = original(*args)
        snapshots.append(args[2])
        if birth.kind == "baseline":
            return BASE, birth
        if birth.child_no == 1 and birth.niche != "slow":
            return changed(4), birth
        return changed(41), birth

    monkeypatch.setattr(search, "_child", generate)
    evaluate = Mock(wraps=baseline.evaluate)
    monkeypatch.setattr(Baseline, "evaluate", evaluate)
    results = []
    for _ in range(2):
        snapshots.clear()
        evaluate.reset_mock()
        judge._play.reset_mock()
        results.append(search._seasons(setup, baseline, 4))
        assert evaluate.call_args_list == [call(changed(4), 4), call(changed(41), 4)]
        judge._play.assert_called_once_with(baseline.inputs, changed(4), 4)
        assert snapshots == [()] * 9 + [(BASE, changed(4))] * 6 + [(BASE,)] * 3
        retained = [e for e in results[-1][1] if e.cell == 1]
        assert [(e.birth.niche, e.birth.season_no, e.birth.child_no) for e in retained] == [
            ("combo", 0, 1),
            ("fast", 0, 1),
        ]
        assert retained[0].evaluation is retained[1].evaluation
        assert retained[0].evaluation.changed == 4
        assert retained[0].evaluation.result.measures.changes_from_current_cards == 16
    assert results[0] == results[1]


def test_ac_m0_09_independent_births(setup, baseline, monkeypatch):
    """AC-M0-09: perturb only combo's fresh stream and compare every birth across three seasons."""
    setup = replace(setup, run=replace(setup.run, seasons=3))
    key, generate = search.stream_key, search._child
    births = {style: [] for style in STYLES}

    def record(*args):
        genes, birth = generate(*args)
        births[birth.niche].append(genome_hash(genes))
        return genes, birth

    def perturb(seed, purpose, niche, number):
        if niche == "combo" and purpose == "fresh":
            number += 10
        return key(seed, purpose, niche, number)

    def run():
        for style in STYLES:
            births[style].clear()
        search._seasons(setup, baseline, 1)
        return {style: tuple(births[style]) for style in STYLES}

    monkeypatch.setattr(search, "_child", record)
    before = run()
    assert before == run()
    monkeypatch.setattr(search, "stream_key", perturb)
    after = run()
    assert after == run()
    assert all(len(before[s]) == len(after[s]) == 9 for s in STYLES)
    assert before["combo"] != after["combo"]
    for style in ("fast", "slow"):
        assert before[style] == after[style]


@pytest.fixture(scope="module")
def search_runs(tmp_path_factory):
    root = Path(__file__).resolve().parents[1]
    assert len(load_train(root / "data/train").pairings) == 3480
    outputs = {}
    access = {}
    for name, seed, workers in (("A", "1", 1), ("B", "913", 1), ("C", "1", 4), ("D", "1", 1)):
        directory = tmp_path_factory.mktemp(name)
        (directory / "examples").mkdir()
        for file in ("cardgame.toml", "baseline_cards.toml"):
            copyfile(root / "examples" / file, directory / "examples" / file)
        target = directory / "data/train"
        target.mkdir(parents=True)
        for file in ("decks.toml", "pairings.toml"):
            copyfile(root / "data/train" / file, target / file)
        if name != "D":
            # A search must ignore even unreadable promotion inputs (INV-2).
            unused = directory / "data/promotion"
            unused.mkdir()
            for file in ("decks.toml", "pairings.toml"):
                (unused / file).write_bytes(b"invalid")

        setup = "examples/cardgame.toml"
        if name == "B":
            setup = "custom.toml"
            (directory / "examples/cardgame.toml").rename(directory / setup)
        script = """
import json
import os
from pathlib import Path
import sys

train = Path("data/train").resolve()
promotion = Path("data/promotion").resolve()
opened = set()
violations = []

def audit(event, args):
    if event == "open" and isinstance(args[0], (str, bytes)):
        path = Path(os.fsdecode(args[0])).resolve()
        if path.is_relative_to(promotion):
            violations.append(str(path))
        if path.parent == train:
            opened.add(path.name)
    elif event == "import" and args[0] == "sporo0.promotion":
        violations.append(args[0])

sys.addaudithook(audit)
from sporo0.search import run_search, save_archive
result = run_search(Path(sys.argv[1]), int(sys.argv[2]), 2, 3)
print(result.proposal.evaluation.digest.hex())
print(save_archive(result))
if "sporo0.promotion" in sys.modules:
    violations.append("sporo0.promotion")
print(json.dumps([sorted(opened), violations]))
"""
        process = subprocess.run(
            [sys.executable, "-c", script, setup, str(workers)],
            cwd=directory,
            env={"PYTHONHASHSEED": seed, "PYTHONPATH": str(root)},
            check=True,
            capture_output=True,
            text=True,
            timeout=180,
        )
        (path,) = (directory / "runs").glob("*/archive.toml")
        assert str(path.relative_to(directory)) in process.stdout
        payload = path.read_bytes()
        data = tomllib.loads(payload.decode())
        assert path.parent.name == data["run"]["run_id"]
        assert data["proposal"]["genome_hash"] in process.stdout
        assert (directory / "data/promotion").exists() == (name != "D")
        outputs[name] = payload
        access[name] = json.loads(process.stdout.splitlines()[-1])
    return outputs, access


@pytest.fixture(scope="module")
def runs(search_runs):
    return search_runs[0]


def test_ac_m0_08_hash_seeds(runs):
    """AC-M0-08: full archives agree across hash seeds 1 and 913 and distinct setup paths."""
    assert runs["A"] == runs["B"]


def test_ac_m0_10_fast_mode(runs):
    """AC-M0-10: seed 42, two seasons, population three, full train schedule."""
    for name in ("A", "B"):
        data = tomllib.loads(runs[name].decode())
        proposal = data["proposal"]
        assert float.fromhex(proposal["overall_score"]) > float.fromhex(data["baseline"]["overall"]["score"])
        assert (proposal["niche"], proposal["season"], proposal["child"]) == ("combo", 1, 1)
        assert proposal["genome_hash"] == "d15edffaa2f133ae22edddd4abbfa97967ec8d3be28219152b1d9e255a61617d"
        assert proposal["overall_score"] == "0x1.a1cf5209e17cfp-7"


def test_ac_m0_16_no_promotion(runs):
    """AC-M0-16: the search completes unchanged with the promotion directory absent."""
    assert runs["A"] == runs["D"]


def test_ac_m0_16_search_access(search_runs):
    """AC-M0-16: observe real train opens but no promotion file open or promotion module import."""
    outputs, access = search_runs
    assert outputs["A"] == outputs["D"]
    for name in ("A", "B", "C", "D"):
        run = tomllib.loads(outputs[name].decode())["run"]
        assert (run["project_seed"], run["population"], run["seasons"]) == (42, 3, 2)
        opened, violations = access[name]
        assert {"decks.toml", "pairings.toml"} <= set(opened)
        assert violations == []


def test_ac_m0_17_worker_counts(runs):
    """AC-M0-17: archive and embedded scores agree with one and four workers."""
    assert runs["A"] == runs["C"]


def _replay_score(base, result, style=None):
    """Recompute the example's three lines from replayed records independently of Baseline.score."""
    ids = {d.id for d in base.inputs.decks if style is None or d.style == style}

    def distance(records):
        return judge.distance_from_50pct_win_rate(tuple(r for r in records if r.id in ids))

    lines = (
        distance(result.records) / distance(base.result.records),
        1.0 + result.measures.changes_from_current_cards / 40,
        result.measures.decks_played / base.result.measures.decks_played,
    )
    total = 0.0
    total += 10 * (1.0 - lines[0])
    total += 1.0 - lines[1]
    total += 2 * (lines[2] - 1.0)
    return {"score": (total / 13).hex(), "normalized": [value.hex() for value in lines]}


def test_saved_archive_contract(runs, setup):
    """D-51, R-M0-13: verify the saved identity, genes, scores and birth references."""
    baseline = judge.baseline_genes(setup)
    train = load_train(Path("data/train"))
    cache = judge.cache_identity(train, baseline)
    for payload in (runs["A"], runs["B"]):
        data = tomllib.loads(payload.decode())
        assert payload == tomli_w.dumps(data).encode()
        assert payload.endswith(b"\n") and not payload.endswith(b"\n\n") and b"\r" not in payload
        run = data["run"]
        run_id = run.pop("run_id")
        assert run_id == sha256(tomli_w.dumps(run).encode()).hexdigest()
        assert run == {
            "format_version": 1,
            "search_version": 1,
            "simulator_version": cache["simulator_version"],
            "scoring_version": cache["scoring_version"],
            "setup_hash": sha256(Path("examples/cardgame.toml").read_bytes()).hexdigest(),
            "baseline_hash": sha256(Path(setup.thrive.baseline).read_bytes()).hexdigest(),
            "cards_hash": cache["cards_hash"],
            "train_hash": cache["set_hash"],
            "project_seed": 42,
            "seasons": 2,
            "population": 3,
        }
        assert data["baseline"]["genome_hash"] == genome_hash(baseline).hex()
        assert tuple(data["baseline"]["niches"]) == STYLES
        for score in (data["baseline"]["overall"], *data["baseline"]["niches"].values()):
            assert score == {"score": (0.0).hex(), "normalized": [(1.0).hex()] * 3}
        cells = data["cells"]
        keys = [(STYLES.index(row["niche"]), row["cell"]) for row in cells]
        assert keys == sorted(set(keys))
        assert {key[0] for key in keys} == {0, 1, 2}
        base = judge.prepare_baseline(train, setup.thrive, baseline, cache, None, 1)
        distinct_scores = False
        for row in cells:
            flat = row["genes"]
            assert len(flat) == 348
            genes = tuple(Values(*flat[i : i + 3]) for i in range(0, 348, 3))
            assert genome_hash(genes).hex() == row["genome_hash"]
            assert row["changed"] == sum(a != b for a, b in zip(genes, baseline, strict=True))
            assert row["cell"] == min(row["changed"] // 4, 9)
            assert row["season_seed"] == season_seed(42, row["season"]).hex()
            assert len(row["parents"]) == {"baseline": 0, "fresh": 1, "bred": 2}[row["kind"]]
            if row["kind"] == "fresh":
                assert row["parents"] == [genome_hash(baseline).hex()]
            replay = base.evaluate(genes, 1)
            assert replay is not None
            overall = _replay_score(base, replay)
            niche = _replay_score(base, replay, row["niche"])
            assert row["overall"] == overall
            assert row["niche_score"] == niche
            if niche["score"] != overall["score"] and niche["normalized"] != overall["normalized"]:
                distinct_scores = True
            for score in (row["niche_score"], row["overall"]):
                assert len(score["normalized"]) == 3
                for value in (score["score"], *score["normalized"]):
                    assert float.fromhex(value).hex() == value
        assert distinct_scores
        winner = min(
            cells,
            key=lambda row: (
                -float.fromhex(row["overall"]["score"]),
                row["genome_hash"],
                row["season"],
                STYLES.index(row["niche"]),
                row["child"],
            ),
        )
        proposal = data["proposal"]
        for key in ("niche", "cell", "genome_hash", "season", "season_seed", "child"):
            assert proposal[key] == winner[key]
        assert proposal["overall_score"] == winner["overall"]["score"]


@pytest.mark.parametrize(
    ("option", "value"),
    [
        ("workers", "0"),
        ("seasons", "0"),
        ("population", "2"),
        ("seasons", str(2**32 + 1)),
        ("population", str(2**32 + 1)),
    ],
)
def test_cli_invalid_override(option, value, capsys, monkeypatch):
    """R-M0-06, R-M0-13: invalid overrides fail before train play."""
    monkeypatch.setattr(search, "train_baseline", Mock(side_effect=AssertionError("started training")))
    with pytest.raises(SystemExit) as error:
        cli.main(["run", "--" + option, value])
    assert error.value.code == 2
    assert option in capsys.readouterr().err


def test_repeat_search_and_save(baseline, setup, tmp_path, monkeypatch):
    """R-M0-13: repeat runs replace the same file, effective overrides name distinct runs."""
    baseline = replace(baseline, genes=judge.baseline_genes(setup))
    monkeypatch.setattr(search, "train_baseline", Mock(return_value=baseline))

    def run(seasons, population):
        path = Path("examples/cardgame.toml")
        first = search.run_search(path, 1, seasons, population)
        assert first == search.run_search(path, 4, seasons, population)
        return first

    result = run(2, 3)
    assert len({result.identity.run_id, run(1, 3).identity.run_id, run(2, 4).identity.run_id}) == 3
    monkeypatch.chdir(tmp_path)
    path = search.save_archive(result)
    first = path.read_bytes()
    assert search.save_archive(result) == path
    assert path.read_bytes() == first
    assert list(path.parent.iterdir()) == [path]

    monkeypatch.setattr(Path, "replace", Mock(side_effect=OSError("failed publish")))
    with pytest.raises(OSError, match="failed publish"):
        search.save_archive(result)
    assert path.read_bytes() == first
    assert list(path.parent.iterdir()) == [path]


@pytest.mark.parametrize("score", [Score((1.0,), float("nan")), Score((float("inf"),), 0.0)])
def test_search_rejects_nonfinite(baseline, score, monkeypatch):
    """D-51: non-finite scores and normalized lines cannot enter the archive."""
    monkeypatch.setattr(Baseline, "score", Mock(return_value=score))
    with pytest.raises(ValueError, match="non-finite"):
        search._scored(baseline, BASE, genome_hash(BASE), baseline.result)


def test_archive_refuses_failed_insert(baseline, monkeypatch):
    """R-M0-06: the store must accept the externally selected cell winner."""
    archive = search._Archive(42)
    monkeypatch.setattr(archive.grid, "add_single", Mock(return_value={"status": 0}))
    with pytest.raises(RuntimeError, match="cell 1"):
        archive.update((), [elite(baseline, 4)])


@pytest.fixture
def cold_run(tmp_path, monkeypatch):
    """Exercise the real train loader and judge with an isolated cache and a simulation spy."""
    root = Path.cwd()
    calls = []

    def play(cards, pairs, workers):
        calls.append((cards == sim.PUBLISHED, workers))
        return [(0, 1)] * len(pairs)

    def prepare(name):
        directory = tmp_path / name
        calls.clear()
        for folder, files in (
            ("examples", ("cardgame.toml", "baseline_cards.toml")),
            ("data/train", ("decks.toml", "pairings.toml")),
        ):
            (directory / folder).mkdir(parents=True)
            for file in files:
                copyfile(root / folder / file, directory / folder / file)
        monkeypatch.chdir(directory)
        return calls

    monkeypatch.setattr(sim, "play_matches", play)
    return prepare


def test_ac_m0_17_simulation_workers(cold_run):
    """AC-M0-17: a cold baseline and every distinct candidate receive the search worker count."""
    archives = []
    for workers in (1, 4):
        calls = cold_run(str(workers))
        search.save_archive(search.run_search(Path("examples/cardgame.toml"), workers, 1, 3))
        assert calls == [(True, workers)] + [(False, workers)] * 6
        (archive,) = Path("runs").glob("*/archive.toml")
        archives.append(archive.read_bytes())
    assert archives[0] == archives[1]


def test_run_hashes_match_parsed_files(cold_run, monkeypatch):
    """D-51: changing either file after its first open cannot change that run's identity or genes."""
    path = Path("examples/cardgame.toml")
    baseline = Path("examples/baseline_cards.toml")
    cold_run("stable")
    expected = search.run_search(path, 1, 1, 3)
    cold_run("changed")
    replacements = {}
    for file, before, after in ((path, b"mutate_pct = 1", b"mutate_pct = 100"), (baseline, b"cost = 1", b"cost = 2")):
        raw = file.read_bytes()
        assert before in raw
        replacement = file.with_suffix(".new")
        replacement.write_bytes(raw.replace(before, after, 1))
        replacements[file.resolve()] = replacement

    opened = []
    original = os.open

    def swap(file, *args, **kwargs):
        descriptor = original(file, *args, **kwargs)
        resolved = Path(file).resolve()
        if resolved in replacements:
            if resolved not in opened:
                replacements[resolved].replace(resolved)
            opened.append(resolved)
        return descriptor

    monkeypatch.setattr(os, "open", swap)
    actual = search.run_search(path, 1, 1, 3)
    assert actual == expected
    assert opened == [path.resolve(), baseline.resolve()]


def test_run_max_counts(tmp_path, monkeypatch):
    """R-M0-16: exactly 2**32 slots fit because indexes start at zero."""
    setup = tomllib.loads(Path("examples/cardgame.toml").read_text())
    setup["run"]["seasons"] = setup["thrive"]["population"] = 2**32
    path = tmp_path / "max.toml"
    path.write_text(tomli_w.dumps(setup))
    parsed = load_setup(path)
    assert parsed.run.seasons == parsed.thrive.population == 2**32
    train = Mock(side_effect=RuntimeError("reached training"))
    monkeypatch.setattr(search, "train_baseline", train)
    with pytest.raises(RuntimeError, match="reached training"):
        search.run_search(Path("examples/cardgame.toml"), seasons=2**32, population=2**32)
    effective = train.call_args.args[0]
    assert effective.run.seasons == effective.thrive.population == 2**32
