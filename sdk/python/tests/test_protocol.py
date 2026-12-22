"""D-63 and protocol v1 SDK contract (AC-M1-04, AC-M1-32)."""

import json
import runpy
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

from sporo_sim import Rng
from sporo_sim.protocol import _decode, _digest, _Fault, _Session, _Sources
from sporo_sim.rng import _case_rng_key

STREAMS = Path(__file__).resolve().parents[3] / "engine/crates/sporo-core/tests/vectors/streams.json"


def test_stream_vectors():
    vectors = json.loads(STREAMS.read_bytes())
    key = bytes.fromhex(vectors["stream_keys"]["fresh"])
    for _ in range(2):
        rng = Rng(key)
        rng.shuffle([])
        rng.shuffle([1])
        assert [rng.word() for _ in vectors["words"]] == vectors["words"]
        for n, expected in vectors["below"].items():
            rng = Rng(key)
            assert [rng.below(int(n)) for _ in expected] == expected
        items = list(range(len(vectors["shuffle"])))
        Rng(key).shuffle(items)
        assert items == vectors["shuffle"]
    for n in (0, -1, 2**32):
        with pytest.raises(ValueError):
            Rng(key).below(n)
    with pytest.raises(ValueError):
        Rng(b"")


def test_case_rng_vectors():
    """AC-M1-02, D-69. Replay each draw from the same case key as Rust."""
    rows = json.loads(STREAMS.read_bytes())["case_rng"]
    assert [int(row["seed"]) for row in rows] == [0, 2**53, 2**53 + 1, 2**64 - 1]
    for row in rows:
        assert _case_rng_key(row["seed"]).hex() == _case_rng_key(int(row["seed"])).hex() == row["key"]
        for seed in (int(row["seed"]), row["seed"], bytes.fromhex(row["key"])):
            for _ in range(2):
                rng = Rng(seed)
                assert [rng.word() for _ in range(4)] == row["words"]
                assert Rng(seed).below(2**31 + 1) == row["below"]
                items = list(range(8))
                Rng(seed).shuffle(items)
                assert items == row["shuffle"]


@pytest.mark.parametrize("seed", [-1, 2**64, "-1", str(2**64), "", "01", "+1", " 1", "９", True, 1.0, None])
def test_case_rng_rejects_invalid_seeds(seed):
    with pytest.raises(ValueError):
        Rng(seed)


@pytest.mark.parametrize("line", [b'{"x":1,"x":2}', b"9007199254740992", b"NaN", b"1e999", b'"\\ud800"', b'"\xff"'])
def test_invalid_wire(line):
    with pytest.raises(ValueError):
        _decode(line)


def test_summary_wire_validation():
    """AC-M1-04, AC-M1-06. Keep the same wire checks without a second full encoding."""
    for literal in (b"1e20", b"-9007199254740992.0", b"Infinity", b"-Infinity", b'"\\udfff"'):
        with pytest.raises(ValueError):
            _decode(b'{"op":"summarize","cases":[{"input":' + literal + b"}]}")
    assert _decode(b'[1e21, 9007199254740991, 0.25, "\\ud83d\\ude00"]') == [1e21, 2**53 - 1, 0.25, "😀"]


def test_protocol_and_hash_mismatches():
    session = _Session()
    with pytest.raises(_Fault, match="protocol"):
        session.call({"op": "hello", "protocol": [2]})
    load = {"op": "load", "tuned": {}, "tuned_hash": _digest({})}
    assert session.call(load) == {}
    with pytest.raises(ValueError, match="duplicate"):
        session.call(load)
    with pytest.raises(ValueError, match="hash"):
        session.call({"op": "simulate", "tuned_hash": "bad"})
    with pytest.raises(ValueError, match="hash"):
        session.call({"op": "table", "rows": [], "table": "bad"})
    with pytest.raises(_Fault, match="missing"):
        session.call({"op": "check", "check": "missing", "params": {}, "tuned": {}, "baseline": {}})


def test_decorators_and_exception_codes(monkeypatch):
    from sporo_sim import protocol

    monkeypatch.setattr(protocol, "_handlers", {key: {} for key in protocol._handlers})

    @protocol.simulate
    def play(tuned, data, seed):
        raise RuntimeError("boom")

    @protocol.measure("score")
    def score(rows):
        return float("inf")

    with pytest.raises(ValueError, match="duplicate"):
        protocol.measure_output("score")(score)

    session = _Session()
    tuned_hash = _digest({})
    session.call({"op": "load", "tuned": {}, "tuned_hash": tuned_hash})
    with pytest.raises(_Fault, match="boom") as error:
        session.call({"op": "simulate", "tuned_hash": tuned_hash, "cases": [{"case": "a", "input": {}, "seed": "4"}]})
    assert error.value.code == "owner_exception" and session.case == "a"
    rows = [{"unit": "a", "record": {}, "tags": {}}]
    table = _digest(rows)
    session.call({"op": "table", "rows": rows, "table": table})
    msg = {"op": "measure", "measure": "score", "table": table, "selections": [[0]]}
    assert session.call(msg) == {"values": ["inf"]}
    with pytest.raises(ValueError, match="selection"):
        session.call({**msg, "selections": [[-1]]})


@pytest.mark.parametrize("value", [1e20, -1e20, 9007199254740992.0])
def test_unsafe_canonical_reply(value, monkeypatch):
    """AC-M1-04. Refuse floats that become unsafe integer tokens on the wire."""
    from sporo_sim import protocol

    monkeypatch.setitem(protocol._handlers["simulate"], "", lambda *_: {"nested": [value]})
    session = _Session()
    session.call({"op": "load", "tuned": {}, "tuned_hash": _digest({})})
    case = {"case": "a" * 64, "input": {}, "seed": "7"}
    with pytest.raises(ValueError, match="unsafe integer"):
        session.call({"op": "simulate", "cases": [case], "tuned_hash": _digest({})})


@pytest.mark.parametrize("location", ["library", "shared", "outbound"])
@pytest.mark.parametrize("audit", [True, False])
def test_listed_symlink_watches_both_source_paths(tmp_path, monkeypatch, location, audit):
    for folder in ("habitats", "library", "shared", "outside"):
        (tmp_path / folder).mkdir()
    target = tmp_path / "shared/a.py"
    target.touch()
    declared = tmp_path / "library/a.py"
    declared.symlink_to(target)
    manifest = tmp_path / "habitats/owner.sim.toml"
    manifest.write_text('simulator.files=["../library/a.py"]\njudging.files=[]')
    sources = _Sources(manifest)
    runpy.run_path(str(declared))
    sources.verify()
    if location == "outbound":
        source = tmp_path / "library/b.py"
        (tmp_path / "outside/b.py").touch()
        source.symlink_to(tmp_path / "outside/b.py")
    else:
        source = tmp_path / location / "b.py"
        source.touch()
    if audit:
        runpy.run_path(str(source))
    else:
        monkeypatch.setitem(sys.modules, "owner_dependency", SimpleNamespace(__file__=str(source)))
    with pytest.raises(ValueError, match=r"unlisted source .*b\.py"):
        sources.verify()
