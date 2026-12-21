"""AC-M0-13: explain two strict fossils and compare their train results."""

import subprocess
import sys
from dataclasses import replace
from pathlib import Path

import pytest

from sporo0 import explain, fossil, search
from sporo0.cli import main
from sporo0.streams import genome_hash, season_seed

A = Path(__file__).parent / "fixtures/fossil-v1.toml"


@pytest.fixture
def second(tmp_path):
    a = fossil.read(A)
    base = a.birth.parent_values[0]
    parents = (a.genes, base)
    identity = replace(a.identity, seasons=2, population=4)
    birth = search.Birth(
        1, season_seed(identity.project_seed, 1), "combo", 0, "bred", tuple(map(genome_hash, parents)), parents
    )
    genes = list(a.genes)
    genes[104] = base[104]
    result = a.baseline.result
    result = replace(result, measures=replace(result.measures, changes_from_current_cards=1))
    winner = replace(a.baseline, result=result)
    b = replace(a, identity=identity, birth=birth, genes=tuple(genes), winner=winner)
    path = tmp_path / "b.toml"
    path.write_bytes(fossil.encode(b))
    return path


def test_why(second, capsys):
    assert main(["why", str(A)]) == 0
    assert (
        capsys.readouterr().out
        == """genes[22].defense parent1=8 fossil=7 baseline=8
genes[104].cost parent1=5 fossil=6 baseline=5
changed from parents: 2
changed from baseline: 2
"""
    )
    assert main(["why", str(second)]) == 0
    assert (
        capsys.readouterr().out
        == """genes[22].defense parent1=7 parent2=8 fossil=7 baseline=8
genes[104].cost parent1=6 parent2=5 fossil=5 baseline=5
changed from parents: 2
changed from baseline: 1
"""
    )


def test_diff(second, capsys):
    assert main(["diff", str(A), str(second)]) == 0
    assert (
        capsys.readouterr().out
        == """winner
deck 0 win rate: 0.45 -> 0.05
deck 1 win rate: 0.45 -> 0.55
deck 2 win rate: 0.6 -> 0.9
overall score: 0.6045298486142084 -> 0.0
combo score: 0.6899999340842939 -> 0.0
fast score: 0.006239250323611005 -> 0.0
slow score: 0.583162327246687 -> 0.0
"""
    )


def test_changed_baseline():
    a = fossil.read(A)
    assert "\nbaseline\ndeck 0 win rate: 0.05 -> 0.45" in explain.diff(a, replace(a, baseline=a.winner))


def test_baseline_lookup(second, tmp_path, monkeypatch, capsys):
    b = fossil.read(second)
    birth = replace(b.birth, parent_values=(b.genes, b.genes), parents=(genome_hash(b.genes),) * 2)
    record = replace(b, birth=birth)
    second.write_bytes(fossil.encode(record))
    monkeypatch.chdir(tmp_path)
    assert main(["why", str(second)]) == 0
    assert capsys.readouterr().out.endswith("changed from baseline: 1\n")
    with pytest.raises(ValueError, match="baseline genes differ"):
        explain.why(replace(record, baseline_genome_hash="0" * 64))


@pytest.mark.parametrize("prefix", [["why"], ["diff", str(A)]])
def test_refusal(prefix, second, capsys):
    second.write_bytes(second.read_bytes() + b"\n")
    with pytest.raises(SystemExit) as error:
        main([*prefix, str(second)])
    assert error.value.code == 2
    captured = capsys.readouterr()
    assert not captured.out
    assert str(second) in captured.err


def test_parentless_baseline():
    a = fossil.read(A)
    birth = replace(a.birth, kind="baseline", child_no=0, parents=(), parent_values=())
    record = replace(a, birth=birth, genes=a.birth.parent_values[0], winner=a.baseline)
    assert explain.why(record) == "baseline (no parents)\nchanged from parents: 0\nchanged from baseline: 0"


def test_cyclic_path(tmp_path, capsys):
    path = tmp_path / "loop"
    path.symlink_to(path)
    with pytest.raises(SystemExit) as error:
        main(["why", str(path)])
    assert error.value.code == 2
    assert str(path) in capsys.readouterr().err


def test_no_promotion_import(second):
    script = """
import sys
from sporo0.cli import main
for args in (["why", sys.argv[1]], ["diff", *sys.argv[1:]]):
    if main(args) != 0:
        raise RuntimeError(args)
    if "sporo0.promotion" in sys.modules:
        raise AssertionError("promotion imported by " + args[0])
"""
    subprocess.run([sys.executable, "-c", script, str(A), str(second)], check=True, timeout=30)
