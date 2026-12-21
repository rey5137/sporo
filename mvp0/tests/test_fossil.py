"""Format 1 canonical bytes, refusal and immutable publication (D-53, AC-M0-12, AC-M0-22)."""

import errno
import fcntl
import tomllib
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from hashlib import sha256
from pathlib import Path
from threading import Event

import pytest
import tomli_w

from sporo0 import fossil, judge, search
from sporo0.streams import genome_hash, season_seed

GOLDEN = Path(__file__).parent / "fixtures/fossil-v1.toml"


def test_fossil_copy(tmp_path):
    """AC-M0-12: decoding needs neither the original filename nor the inputs."""
    copy = tmp_path / "copy.toml"
    copy.write_bytes(GOLDEN.read_bytes())
    record = fossil.read(copy)
    assert fossil.encode(record) == GOLDEN.read_bytes()
    assert record == fossil.read(GOLDEN)
    digest = sha256(
        b"sporo0/fossil/v1\0"
        + bytes.fromhex(record.identity.run_id)
        + bytes.fromhex(record.promotion_hash)
        + genome_hash(record.genes)
    )
    assert record.id == f"sporo0-{digest.hexdigest()}"
    assert record.birth.parents == (bytes.fromhex(record.baseline_genome_hash),)


@pytest.mark.parametrize("seed", [0, (1 << 64) - 1])
@pytest.mark.parametrize("kind", ["baseline", "bred", "fresh"])
def test_fossil_boundary_seeds(tmp_path, seed, kind):
    """AC-M0-12: unsigned decimal project seeds, repeated bred parents and signed zero survive."""
    record = fossil.read(GOLDEN)
    identity = replace(record.identity, project_seed=seed, seasons=2)
    baseline = record.birth.parent_values[0]
    if kind == "baseline":
        record = replace(record, genes=baseline, winner=record.baseline)
    season, child, values = {
        "baseline": (0, 0, ()),
        "bred": (1, 0, (baseline, baseline)),
        "fresh": (0, 1, (baseline,)),
    }[kind]
    birth = search.Birth(
        season, season_seed(seed, season), "combo", child, kind, tuple(genome_hash(g) for g in values), values
    )
    record = replace(record, identity=identity, birth=birth, promotion=replace(record.promotion, whole=-0.0))
    path = tmp_path / "copy.toml"
    path.write_bytes(fossil.encode(record))
    assert fossil.read(path) == record
    assert fossil.encode(fossil.read(path)) == path.read_bytes()
    assert f'project_seed = "{seed}"' in path.read_text()
    assert 'whole = "-0x0.0p+0"' in path.read_text()


@pytest.mark.parametrize(("fmt", "reason"), [(None, "missing"), (True, "True"), (1.0, "1.0"), ("1", "'1'"), (2, "2")])
def test_fossil_format_first(tmp_path, fmt, reason):
    """RFC 0001, AC-M0-12: report format before other absent fields."""
    path = tmp_path / "copy.toml"
    path.write_text(tomli_w.dumps({"fossil": {} if fmt is None else {"format": fmt}}))
    with pytest.raises(ValueError) as error:
        fossil.read(path)
    prefix = f"{path}: "
    assert str(error.value).startswith(prefix)
    diagnostic = str(error.value).removeprefix(prefix)
    assert diagnostic == ("missing fossil format" if fmt is None else f"unsupported fossil format {reason}")


@pytest.mark.parametrize(
    ("field", "value", "reason"),
    [
        ("seasons", True, "expected integer"),
        ("seasons", 0, "run.seasons outside"),
        ("seasons", (1 << 32) + 1, "run.seasons outside"),
        ("population", 2, "thrive.population outside"),
        ("simulator_version", 0, "simulator_version"),
    ],
)
def test_fossil_run_limits(tmp_path, field, value, reason):
    """AC-M0-12: re-encode the run and fossil ids so only the invalid setting is under test."""
    record = fossil.read(GOLDEN)
    identity = replace(record.identity, **{field: value})
    path = tmp_path / "copy.toml"
    path.write_bytes(fossil.encode(replace(record, identity=identity)))
    with pytest.raises(ValueError, match=reason):
        fossil.read(path)


@pytest.mark.parametrize(
    ("field", "value", "reason"),
    [
        ("cost", 13, "invalid cost gene"),
        ("attack", True, "expected integer"),
        ("attack", 13, "invalid attack gene"),
        ("defense", 0, "invalid defense gene"),
    ],
)
def test_fossil_gene_limits(tmp_path, field, value, reason):
    """AC-M0-12: preserve the change count and identities corresponding to the malformed genome."""
    record = fossil.read(GOLDEN)
    genes = (replace(record.genes[0], **{field: value}), *record.genes[1:])
    changes = judge.changes_from_current_cards(genes, record.birth.parent_values[0])
    result = record.winner.result
    measures = replace(result.measures, changes_from_current_cards=changes)
    winner = replace(record.winner, result=replace(result, measures=measures))
    path = tmp_path / "copy.toml"
    path.write_bytes(fossil.encode(replace(record, genes=genes, winner=winner)))
    with pytest.raises(ValueError, match=reason):
        fossil.read(path)


@pytest.mark.parametrize("source", ["winner", "fresh", "bred"])
def test_fossil_change_count(tmp_path, source):
    """AC-M0-12: compare the winner with a baseline present in any stored genome slot."""
    record = fossil.read(GOLDEN)
    baseline = record.birth.parent_values[0]
    if source == "winner":
        birth = replace(record.birth, child_no=0, kind="baseline", parents=(), parent_values=())
        record = replace(record, birth=birth, genes=baseline, winner=record.baseline)
    elif source == "bred":
        identity = replace(record.identity, seasons=2)
        parents = (record.genes, baseline)
        birth = search.Birth(
            1,
            season_seed(identity.project_seed, 1),
            "combo",
            0,
            "bred",
            tuple(genome_hash(g) for g in parents),
            parents,
        )
        record = replace(record, identity=identity, birth=birth)
    path = tmp_path / "copy.toml"
    path.write_bytes(fossil.encode(record))
    assert fossil.read(path) == record
    data = tomllib.loads(path.read_text())
    data["train"]["winner"]["changes_from_current_cards"] = 1 if source == "winner" else 0
    path.write_text(tomli_w.dumps(data))
    with pytest.raises(ValueError, match="change count differs from stored genes"):
        fossil.read(path)


@pytest.mark.parametrize(
    ("key", "invalid"),
    [
        ("fossil.id", "sporo0-" + "0" * 64),
        ("fossil.genome_hash", "0" * 64),
        ("fossil.run_id", "0" * 64),
        ("fossil.baseline_genome_hash", "1" * 64),
        ("inputs.promotion_hash", "a" * 63),
        ("inputs.cards_hash", "F" * 64),
        ("run.project_seed", 42),
        ("run.project_seed", "042"),
        ("run.project_seed", "-1"),
        ("run.project_seed", str(1 << 64)),
        ("versions.ribs", 1),
        ("versions.numpy", ""),
        ("versions.extra", "1"),
        ("birth.season", 1),
        ("birth.child", -1),
        ("birth.child", 3),
        ("birth.child", True),
        ("birth.niche", "other"),
        ("birth.kind", "bred"),
        ("birth.season_seed", "0" * 64),
        ("birth.parents", []),
        ("birth.parents", ["a" * 64]),
        ("genes.parent_values", []),
        ("genes.parent_values", [[]]),
        ("genes.values", [0]),
        ("genes.parent_values.0.0", 12),
        ("train.winner.overall.normalized", []),
        ("train.winner.combo.normalized.0", "nan"),
        ("train.winner.fast.score", "0.0"),
        ("train.winner.slow.score", "inf"),
        ("train.winner.matches.0", 0),
        ("train.winner.wins.0", -1),
        ("train.winner.wins.1", True),
        ("train.winner.wins", []),
        ("train.winner.decks_played", 0),
        ("train.baseline.overall.score", (1.0).hex()),
        ("train.baseline.changes_from_current_cards", 1),
        ("train.winner.changes_from_current_cards", -1),
        ("promotion.resamples", 9999),
        ("promotion.index", 499),
        ("promotion.minimum_gain", (0.04).hex()),
        ("promotion.lower", (0.05).hex()),
        ("promotion.lower", "-inf"),
        ("promotion.whole", "undefined"),
        ("promotion.verdict", "fail"),
        ("promotion.verdict", "undefined"),
    ],
)
def test_fossil_refuses_fields(tmp_path, key, invalid):
    """AC-M0-12: reject invalid fields even in an otherwise canonical document."""
    data = tomllib.loads(GOLDEN.read_text())
    target = data
    *parts, last = key.split(".")
    for part in parts:
        target = target[int(part) if part.isdigit() else part]
    index = int(last) if last.isdigit() else last
    if isinstance(target, list) or index in target:
        assert type(target[index]) is not type(invalid) or target[index] != invalid
    target[index] = invalid
    path = tmp_path / "copy.toml"
    path.write_text(tomli_w.dumps(data))
    with pytest.raises(ValueError, match=path.name):
        fossil.read(path)


@pytest.mark.parametrize("change", ["missing", "reordered", "duplicate", "newline", "crlf", "bom"])
def test_fossil_refuses_encoding(tmp_path, change):
    """AC-M0-12: key order, schema and bytes are closed in format 1."""
    data = tomllib.loads(GOLDEN.read_text())
    raw = GOLDEN.read_bytes()
    if change in ("missing", "reordered"):
        value = data["train"]["winner"].pop("wins")
        if change == "reordered":
            data["train"]["winner"]["wins"] = value
        raw = tomli_w.dumps(data).encode()
    else:
        raw = {
            "duplicate": raw + b'verdict = "pass"\n',
            "newline": raw + b"\n",
            "crlf": raw.replace(b"\n", b"\r\n"),
            "bom": b"\xef\xbb\xbf" + raw,
        }[change]
    path = tmp_path / "copy.toml"
    path.write_bytes(raw)
    with pytest.raises(ValueError, match=path.name):
        fossil.read(path)


def test_fossil_immutable(tmp_path, monkeypatch):
    """AC-M0-22: identical reruns keep the inode, version drift cannot overwrite the same proposal."""
    monkeypatch.chdir(tmp_path)
    record = fossil.read(GOLDEN)
    path = fossil.publish(record)
    assert path == Path("fossils") / f"{record.id}.toml"
    inode = path.stat().st_ino
    monkeypatch.setattr(fossil, "TemporaryDirectory", lambda **kwargs: pytest.fail("rewriting existing fossil"))
    assert fossil.publish(record) == path and path.stat().st_ino == inode
    other = replace(record, versions=replace(record.versions, numpy="9.0.0"))
    with pytest.raises(ValueError, match=path.name):
        fossil.publish(other)
    assert path.read_bytes() == GOLDEN.read_bytes() and list(path.parent.iterdir()) == [path]


def test_fossil_concurrent_publish(tmp_path, monkeypatch):
    """AC-M0-22: an identical publisher waits for temporary link cleanup before comparing bytes."""
    monkeypatch.chdir(tmp_path)
    record = fossil.read(GOLDEN)
    linked, competing, resume = Event(), Event(), Event()
    link, lock = Path.hardlink_to, fcntl.flock

    def pause(destination, source):
        link(destination, source)
        assert destination.stat().st_nlink == 2
        linked.set()
        assert resume.wait(10)

    def observe(fd, operation):
        if linked.is_set():
            competing.set()
        return lock(fd, operation)

    monkeypatch.setattr(Path, "hardlink_to", pause)
    monkeypatch.setattr(fcntl, "flock", observe)
    with ThreadPoolExecutor(max_workers=2) as pool:
        first = pool.submit(fossil.publish, record)
        try:
            assert linked.wait(5)
            second = pool.submit(fossil.publish, record)
            # Without serialization the second call finishes while both names still exist.
            second.add_done_callback(lambda future: competing.set())
            assert competing.wait(5)
        finally:
            resume.set()
        path = first.result()
        assert second.result() == path
    assert path.read_bytes() == GOLDEN.read_bytes()
    assert path.stat().st_nlink == 1 and list(path.parent.iterdir()) == [path]


@pytest.mark.parametrize("conflict", [False, True])
def test_fossil_publish_race(tmp_path, monkeypatch, conflict):
    """AC-M0-22: another publisher winning the link race can never be overwritten."""
    monkeypatch.chdir(tmp_path)
    record = fossil.read(GOLDEN)
    path = Path("fossils") / f"{record.id}.toml"
    payload = b"other" if conflict else GOLDEN.read_bytes()
    link = Path.hardlink_to

    def race(destination, source):
        destination.write_bytes(payload)
        link(destination, source)

    monkeypatch.setattr(Path, "hardlink_to", race)
    if conflict:
        with pytest.raises(ValueError, match=path.name):
            fossil.publish(record)
    else:
        assert fossil.publish(record) == path
    assert path.read_bytes() == payload and list(path.parent.iterdir()) == [path]


def test_fossil_publish_symlink_race(tmp_path, monkeypatch):
    """INV-2, AC-M0-22: even identical bytes behind a racing promotion symlink must never be read."""
    monkeypatch.chdir(tmp_path)
    record = fossil.read(GOLDEN)
    protected = tmp_path / "data/promotion/decks.toml"
    protected.parent.mkdir(parents=True)
    protected.write_bytes(GOLDEN.read_bytes())
    path = Path("fossils") / f"{record.id}.toml"
    link = Path.hardlink_to

    def race(destination, source):
        destination.symlink_to(protected)
        link(destination, source)

    monkeypatch.setattr(Path, "hardlink_to", race)
    with pytest.raises(OSError) as error:
        fossil.publish(record)
    assert error.value.errno == errno.ELOOP
    assert path.readlink() == protected and list(path.parent.iterdir()) == [path]


def test_fossil_invalid_publication(tmp_path, monkeypatch):
    """AC-M0-12: a nonpassing in-memory result never reaches disk."""
    monkeypatch.chdir(tmp_path)
    record = fossil.read(GOLDEN)
    with pytest.raises(ValueError, match="passing promotion"):
        fossil.publish(replace(record, promotion=replace(record.promotion, verdict="fail")))
    assert not Path("fossils").exists()
