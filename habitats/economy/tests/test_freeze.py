"""The freeze (AC-M1-38, D-68) in temporary repositories, and the comparators on tiny sets (AC-M1-25).

No test draws a promotion set from a seed under 10^9 (INV-2).
"""

import os
import re
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

import freeze
import generate
import pilot
import pytest

ROOT = Path(__file__).resolve().parents[3]
SMALL = {"train": (4,), "tuning": (2,), "scratch": (3,), "promotion": (2, 5)}
SEEDS = {"train": 1, "tuning": 2, "scratch": 3, "promotion": 10**9 + 7, "random": 5}
FILES = [
    "habitats/economy.sim.toml",
    "habitats/economy/run.py",
    "habitats/economy/economy.py",
    "habitats/economy/published.py",
    "habitats/economy/numbers.json",
    "habitats/economy/measures.py",
    "sdk/python/sporo_sim/__init__.py",
    "sdk/python/sporo_sim/protocol.py",
    "sdk/python/sporo_sim/rng.py",
    "examples/economy.toml",
    "examples/baseline_economy.toml",
    "templates/number-tuning/template.toml",
    "habitats/economy/generate.py",
    "habitats/economy/pilot.py",
    "habitats/economy/pilot.md",
    "habitats/economy/freeze.py",
    "habitats/economy/LICENSE-particle-clicker",
]
LOG = "habitats/economy/pilot.md"
WROTE = f"wrote {freeze.FREEZE}; commit it, then run check\n"
HOLDS = "the freeze holds\n"


def git(root, *arguments):
    env = {name: value for name, value in os.environ.items() if not name.startswith("GIT_")}
    env |= {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}
    identity = ["-c", "user.name=test", "-c", "user.email=test@example.com", "-c", "maintenance.auto=false"]
    subprocess.run(["git", "-C", root, *identity, *arguments], env=env, check=True, capture_output=True, timeout=60)


def commit(root):
    git(root, "add", "-A")
    git(root, "commit", "-m", "test")


def edit(root, name, old, new):
    text = (root / name).read_text(encoding="utf-8")
    assert text.count(old) == 1, old
    (root / name).write_text(text.replace(old, new), encoding="utf-8")


def python_on_path(patch, folder, line):
    """Put a `python3` first on PATH that runs one shell line."""
    folder.mkdir()
    (folder / "python3").write_text(f"#!/bin/sh\n{line}\n", encoding="utf-8")
    (folder / "python3").chmod(0o755)
    patch.setenv("PATH", f"{folder}{os.pathsep}{os.environ['PATH']}")


@pytest.fixture(scope="module", autouse=True)
def same_python(tmp_path_factory):
    """The simulator's `python3` gives the version that runs the tests. A shell answers faster than a Python."""
    with pytest.MonkeyPatch.context() as patch:
        python_on_path(patch, tmp_path_factory.mktemp("path") / "bin", f"echo {freeze.platform.python_version()}")
        yield


@pytest.fixture(scope="module")
def made(tmp_path_factory, same_python):
    """One repository before the freeze and one after it, for the tests to copy."""
    before = tmp_path_factory.mktemp("made") / "before"
    for name in FILES:
        (before / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / name, before / name)
    text = (before / LOG).read_text(encoding="utf-8")
    (before / LOG).write_text(re.sub(r"(?m)^\| Bytes \| \w+ ", "| Bytes | pass ", text), encoding="utf-8")
    git(before.parent, "init", "--template=", "before")
    commit(before)
    after = before.with_name("after")
    shutil.copytree(before, after)
    assert write(after) == 0
    commit(after)
    return before, after


@pytest.fixture
def ready(made, tmp_path):
    return Path(shutil.copytree(made[0], tmp_path / "repo"))


@pytest.fixture
def frozen(made, tmp_path):
    return Path(shutil.copytree(made[1], tmp_path / "frozen"))


def write(root, **changes):
    options = {f"{name}-seed": seed for name, seed in SEEDS.items()}
    options |= {"count": 6000, "sigma": "0.0793", "delta": "0.0540"}
    options |= {name.replace("_", "-"): value for name, value in changes.items()}
    return freeze.main(["write", *(f"--{name}={value}" for name, value in options.items())], root, SMALL)


def check(root):
    return freeze.main(["check"], root, SMALL)


def refused(root, capsys, status, *lines):
    """The command failed for these reasons and no other."""
    assert capsys.readouterr().out.splitlines() == list(lines)
    assert status == 1


def tree(root):
    return sorted(path.relative_to(root).as_posix() for path in root.rglob("*") if ".git" not in path.parts)


# write


def test_same_inputs_give_the_same_bytes(ready, frozen_bytes, capsys):
    before = tree(ready)
    assert write(ready) == 0
    assert capsys.readouterr().out == WROTE
    assert (ready / freeze.FREEZE).read_bytes() == frozen_bytes
    # No set reaches the disk.
    assert tree(ready) == sorted([*before, freeze.FREEZE])


@pytest.fixture
def frozen_bytes(made):
    return (made[1] / freeze.FREEZE).read_bytes()


def test_what_the_file_holds(frozen_bytes, tmp_path):
    text = frozen_bytes.decode()
    found = tomllib.loads(text)
    assert list(found) == ["format", "game_commit", "python", "sigma", "delta", "random", "heuristic", "files", "sets"]
    assert found["game_commit"] == "d6762d54eced10cca613262072fe5b44d157aa38"
    assert found["python"] == ".".join(map(str, sys.version_info[:3]))
    assert (found["sigma"], found["delta"]) == ("0.0793", "0.0540")
    assert found["random"] == {"count": 6000, "seed": "5"}
    assert found["heuristic"] == {f"workers.{tier}.cost_step": 20 for tier in range(1, 9)}
    assert pilot.placed(found["heuristic"]) == pilot.shifted([10, 0, 0, 0])
    assert list(found["files"]) == FILES
    assert {name: (entry["seed"], entry["per_type"]) for name, entry in found["sets"].items()} == {
        "train": ("1", 4),
        "tuning": ("2", 2),
        "scratch": ("3", 3),
        "promotion": (str(10**9 + 7), 2),
    }
    # The hash is that of the file that the generator writes.
    generate.main(["scratch", "--seed", "3", "--per-type", "3"], tmp_path)
    assert found["sets"]["scratch"]["sha256"] == freeze.file_hash(tmp_path, "scratch.jsonl")
    assert str(ROOT) not in text


def test_set_sizes_are_those_of_the_generator():
    """RFC 0002 §10: 1 000 or 3 000 promotion players per type."""
    assert freeze.main.__defaults__[-1] is generate.PER_TYPE
    assert generate.PER_TYPE == {"train": (1000,), "tuning": (300,), "scratch": (1000,), "promotion": (1000, 3000)}


@pytest.mark.parametrize(
    "changes, reason",
    [
        ({"sigma": "0.0794"}, "--sigma is 0.0794 and must be 0.0793"),
        ({"delta": "0.054"}, "--delta is 0.054 and must be 0.0540"),
        ({"count": 5999}, "--count is 5999 and must be 6000"),
        ({"per_type": 5}, "--per-type is 5 and must be 2"),
    ],
)
def test_write_refuses_other_numbers(ready, capsys, monkeypatch, changes, reason):
    monkeypatch.setattr(generate, "players", None)  # nothing is drawn before the refusal
    refused(ready, capsys, write(ready, **changes), reason)
    assert not (ready / freeze.FREEZE).exists()


@pytest.mark.parametrize(
    "old, new, reason",
    [
        ("| Bytes | pass |", "| Bytes | open |", "the row Bytes is open"),
        ("| Gate | pass |", "| Gate | **fail** |", "the row Gate is **fail**"),
        ("| Fit | pass |", "| Other | pass |", None),
        ("| Fit | pass |", "Fit | pass |", None),
        ("| Fit | pass |", "| Gate | pass |", None),
        ("| Fit | pass |", " | Gate | **fail** |  |  |\n| Fit | pass |", None),
        ("| Gate | pass |", "| Gate | pass | also | ", None),
        ("|---|---|---|---|\n", "", "the table must start with"),
        ("| Row of §10 | Result |", "| Row of §10 | Before |", "the table must start with"),
        ("|---|---|---|---|\n", "| Gate | **fail** |  |  |\n", "the table must start with"),
    ],
)
def test_write_refuses_a_pilot_that_did_not_pass(ready, capsys, monkeypatch, old, new, reason):
    monkeypatch.setattr(generate, "players", None)
    edit(ready, LOG, old, new)
    commit(ready)
    reason = reason or "the table must have the rows Time, Reach, Headroom, Fit, Gate, Bytes, once each, with 4 cells"
    if reason.endswith("start with"):
        reason += " | Row of §10 | Result | Numbers | If not | and a row of dashes"
    refused(ready, capsys, write(ready), f"{LOG}: {reason}")


@pytest.mark.parametrize("sigma, size", [("1.0000", 2), ("1.0001", 5)])
def test_promotion_size_follows_sigma(ready, capsys, sigma, size):
    edit(ready, LOG, "info: sigma 0.0793, delta", f"info: sigma {sigma}, delta")
    commit(ready)
    other = 7 - size
    refused(ready, capsys, write(ready, sigma=sigma, per_type=other), f"--per-type is {other} and must be {size}")
    assert write(ready, sigma=sigma, per_type=size) == 0
    assert tomllib.loads((ready / freeze.FREEZE).read_text())["sets"]["promotion"]["per_type"] == size


def test_count_is_seasons_by_population_by_niches(ready, capsys):
    edit(ready, "examples/economy.toml", "seasons = 100", "seasons = 7")
    edit(ready, "examples/economy.toml", "population = 20", "population = 11")
    commit(ready)
    refused(ready, capsys, write(ready), "--count is 6000 and must be 231")


def test_write_refuses_an_uncommitted_file(ready, capsys, monkeypatch):
    monkeypatch.setattr(generate, "players", None)
    name = "habitats/economy/measures.py"
    with (ready / name).open("a") as file:
        file.write("\n")
    refused(ready, capsys, write(ready), f"{name} differs from HEAD")
    git(ready, "add", "-A")
    refused(ready, capsys, write(ready), f"{name} differs from HEAD")
    git(ready, "reset", "--hard")
    (ready / "sdk/python/sporo_sim/extra.py").touch()
    refused(ready, capsys, write(ready), "sdk/python/sporo_sim/extra.py is not in HEAD")


def test_write_refuses_a_log_without_its_lines(ready, capsys):
    edit(ready, LOG, "Genome: ", "Genes: ")
    commit(ready)
    status, out = write(ready), capsys.readouterr().out
    assert status == 1 and out.startswith("heuristic: ValueError") and len(out.splitlines()) == 1


def test_a_second_write_changes_nothing(frozen, frozen_bytes, capsys):
    refused(frozen, capsys, write(frozen, scratch_seed=9), f"{freeze.FREEZE} already exists")
    assert (frozen / freeze.FREEZE).read_bytes() == frozen_bytes


def freeze_again(root):
    """The promotion seed of the test is spent, and no other seed is."""
    old, new = write(root), write(root, promotion_seed=10**9 + 8)
    (root / freeze.FREEZE).unlink()
    return old, new


SPENT = "--promotion-seed 1000000007 is in an earlier freeze, so its set is spent (D-60)"


def test_a_promotion_seed_serves_one_freeze(frozen, capsys):
    (frozen / freeze.FREEZE).unlink()
    assert freeze_again(frozen) == (1, 0)
    assert capsys.readouterr().out == f"{SPENT}\n{WROTE}"
    commit(frozen)
    assert freeze_again(frozen) == (1, 0)
    # Another freeze on top does not hide the first.
    assert write(frozen, promotion_seed=10**9 + 9) == 0
    commit(frozen)
    (frozen / freeze.FREEZE).unlink()
    assert freeze_again(frozen) == (1, 0)


def test_a_freeze_of_another_branch_or_a_damaged_one_counts(ready, capsys):
    git(ready, "checkout", "-b", "other")
    (ready / freeze.FREEZE).write_text('[sets.promotion]\nseed = "1000000007"\nper_type = [\n', encoding="utf-8")
    commit(ready)
    git(ready, "checkout", "-")
    assert not (ready / freeze.FREEZE).exists()
    assert freeze_again(ready) == (1, 0)
    assert capsys.readouterr().out.splitlines()[0] == SPENT


def test_write_refuses_a_shallow_clone(ready, tmp_path, capsys):
    (ready / "later").touch()
    commit(ready)
    clone = tmp_path / "clone"
    git(tmp_path, "clone", "--depth", "1", ready.as_uri(), str(clone))
    reason = "the clone is shallow, so an earlier freeze may be hidden; run git fetch --unshallow"
    refused(clone, capsys, write(clone), reason)
    git(clone, "fetch", "--unshallow")
    assert write(clone) == 0


def share_a_player(monkeypatch):
    """The scratch set takes one player of the train set."""
    draw = generate.players

    def players(name, seed, per_type):
        rows = draw(name, seed, per_type)
        return [draw("train", 1, 4)[0], *rows[1:]] if name == "scratch" else rows

    monkeypatch.setattr(generate, "players", players)


def test_sets_may_not_share_a_player(ready, frozen, capsys, monkeypatch):
    share_a_player(monkeypatch)
    refused(ready, capsys, write(ready), "sets train and scratch share players: 1")
    assert not (ready / freeze.FREEZE).exists()


@pytest.mark.parametrize("name", [*SEEDS, "count", "sigma", "delta"])
def test_write_has_no_default(ready, capsys, name):
    options = {f"{name}-seed": seed for name, seed in SEEDS.items()} | {"count": 1, "sigma": "1", "delta": "1"}
    del options[name if name in options else f"{name}-seed"]
    with pytest.raises(SystemExit) as stopped:
        freeze.main(["write", *(f"--{key}={value}" for key, value in options.items())], ready, SMALL)
    assert stopped.value.code == 2 and "required" in capsys.readouterr().err


# check


def test_fresh_freeze_passes(frozen, capsys):
    before = tree(frozen)
    for _ in range(2):
        assert check(frozen) == 0
        assert capsys.readouterr().out == HOLDS
    assert tree(frozen) == before


@pytest.mark.parametrize("name", FILES)
def test_one_changed_byte_in_a_file_fails(frozen, capsys, name):
    """The byte is whitespace, so every file still loads and only its hash can tell."""
    data = (frozen / name).read_bytes()
    assert data.endswith(b"\n")
    (frozen / name).write_bytes(data[:-1] + b" ")
    commit(frozen)
    status, lines = check(frozen), capsys.readouterr().out.splitlines()
    assert status == 1 and len(lines) == 1
    assert re.fullmatch(rf"files {re.escape(name)}: frozen [0-9a-f]{{64}}, now [0-9a-f]{{64}}", lines[0])


@pytest.mark.parametrize("name", FILES)
def test_a_missing_or_broken_file_is_named(frozen, capsys, name):
    for spoil in (lambda path: path.write_bytes(b"\xff= ["), Path.unlink):
        spoil(frozen / name)
        status, out = check(frozen), capsys.readouterr().out
        assert status == 1 and name in out


def test_every_frozen_file_must_be_in_head(frozen, capsys):
    """The working copy still matches the freeze, but HEAD does not."""
    data = {name: (frozen / name).read_bytes() for name in FILES}
    for name in FILES:
        (frozen / name).write_bytes(data[name] + b"\n")
    commit(frozen)
    for name in FILES:
        (frozen / name).write_bytes(data[name])
    refused(frozen, capsys, check(frozen), *(f"{name} differs from HEAD" for name in FILES))


def test_modules_that_could_hide_a_frozen_one_fail(ready, frozen, capsys):
    hiding = {
        "habitats/economy/economy.abi3.so": "habitats/economy/economy.abi3.so",
        "habitats/economy/json.py": "habitats/economy/json.py",
        "habitats/economy/sporo_sim/__init__.pyc": "habitats/economy/sporo_sim",
        "sdk/python/json/__init__.py": "sdk/python/json",
        "sdk/python/sporo_sim.py": "sdk/python/sporo_sim.py",
        "sdk/python/sporo_sim/rng.cpython-312-darwin.so": "sdk/python/sporo_sim/rng.cpython-312-darwin.so",
        "sdk/python/sporo_sim/rng.pyc": "sdk/python/sporo_sim/rng.pyc",
        "sdk/python/tomllib.py": "sdk/python/tomllib.py",
    }
    lines = [f"{shown} can be imported but is not frozen" for shown in hiding.values()]
    for root, command in ((ready, write), (frozen, check)):
        for name in hiding:
            (root / name).parent.mkdir(exist_ok=True)
            (root / name).touch()
        refused(root, capsys, command(root), *lines)


def test_folders_that_hide_nothing_pass(frozen, capsys):
    """What a checkout holds besides the sources: tests, caches and an installed package's data."""
    for name in ("tests/test_a.py", ".venv/lib/a.py", "sporo_sim.egg-info/PKG-INFO", "sporo_sim/__pycache__/rng.pyc"):
        (frozen / "sdk/python" / name).parent.mkdir(parents=True, exist_ok=True)
        (frozen / "sdk/python" / name).touch()
    (frozen / "habitats/economy/tests").mkdir()
    (frozen / "habitats/economy/tests/conftest.py").touch()
    assert check(frozen) == 0
    assert capsys.readouterr().out == HOLDS


def test_a_new_source_file_fails(frozen, capsys):
    (frozen / "sdk/python/sporo_sim/extra.py").touch()
    commit(frozen)
    status, out = check(frozen), capsys.readouterr().out
    assert status == 1 and out.startswith("files sdk/python/sporo_sim/extra.py: frozen missing, now ")


SHA = "[0-9a-f]{64}"


@pytest.mark.parametrize(
    "pattern, new, reason",
    [
        ('game_commit = "d', 'game_commit = "e', "game_commit: frozen e6.*, now d6.*"),
        ('python = "', 'python = "9', "python: frozen 9.*"),
        ('sigma = "0.0793"', 'sigma = "0.0792"', "sigma: frozen 0.0792, now 0.0793"),
        ('delta = "0.0540"', 'delta = "0.054"', "delta: frozen 0.054, now 0.0540"),
        ("count = 6000", "count = 6001", "random count: frozen 6001, now 6000"),
        ("count = 6000", "count = 6000.0", "random count: frozen 6000.0, now 6000"),
        ('seed = "5"', "seed = 5", "random seed: frozen 5, now ValueError.*"),
        ('"workers.3.cost_step" = 20', '"workers.3.cost_step" = 19', "heuristic workers.3.cost_step: .*"),
        ('seed = "1"', 'seed = "11"', f"sets train sha256: frozen {SHA}, now {SHA}"),
        ('seed = "2"', 'seed = "12"', f"sets tuning sha256: frozen {SHA}, now {SHA}"),
        ('seed = "3"', 'seed = "13"', f"sets scratch sha256: frozen {SHA}, now {SHA}"),
        ('seed = "1000000007"', 'seed = "1000000008"', f"sets promotion sha256: frozen {SHA}, now {SHA}"),
        ("per_type = 4", "per_type = 5", "sets train per_type: frozen 5, now 4"),
        ("format = 1", "", "format: frozen missing, now 1"),
        ("format = 1", "format = 1\nextra = 1", "extra: frozen 1, now missing"),
        ("per_type = 3", "", "sets scratch per_type: frozen missing, now 3"),
        ("[sets.train]", "[sets.other]\nx = 1\n[sets.train]", "sets other x: frozen 1, now missing"),
        ("[sets.train]", "[other]\n[sets.train]", f"{freeze.FREEZE} has the right entries but not .*"),
        ("Do not edit it", "Edit it", f"{freeze.FREEZE} has the right entries but not .*"),
    ],
)
def test_an_edited_entry_fails_even_when_committed(frozen, capsys, pattern, new, reason):
    edit(frozen, freeze.FREEZE, pattern, new)
    commit(frozen)
    status, lines = check(frozen), capsys.readouterr().out.splitlines()
    assert status == 1 and len(lines) == 1, lines
    assert re.fullmatch(reason, lines[0])


def test_a_set_without_a_seed_fails(frozen, capsys):
    edit(frozen, freeze.FREEZE, 'seed = "1000000007"\n', "")
    commit(frozen)
    status, lines = check(frozen), capsys.readouterr().out.splitlines()
    assert status == 1
    assert [line.split(":")[0] for line in lines] == ["sets promotion seed", "sets promotion sha256"]


def test_a_changed_generator_fails(frozen, capsys, monkeypatch):
    """The sets are drawn again, not only their seeds compared."""
    monkeypatch.setitem(generate.TRAITS["clicker"], "minutes", (20, 41))
    status, lines = check(frozen), capsys.readouterr().out.splitlines()
    assert status == 1
    assert [line.split(":")[0] for line in lines] == [f"sets {name} sha256" for name in generate.PER_TYPE]


def test_check_refuses_a_shared_player(frozen, capsys, monkeypatch):
    share_a_player(monkeypatch)
    status, lines = check(frozen), capsys.readouterr().out.splitlines()
    assert status == 1 and lines[0] == "sets train and scratch share players: 1"


def test_the_simulators_python_must_be_the_frozen_one(ready, frozen, tmp_path, capsys, monkeypatch):
    """The engine starts the `python3` on PATH, whatever runs this command."""
    now = freeze.platform.python_version()
    python_on_path(monkeypatch, tmp_path / "bin", "echo 3.12.0")
    other = f"the simulator runs Python 3.12.0, but this command runs {now}"
    refused(ready, capsys, write(ready), other)
    refused(frozen, capsys, check(frozen), other, f"python: frozen {now}, now 3.12.0")
    # The two agree, but not with the freeze.
    monkeypatch.setattr(freeze.platform, "python_version", lambda: "3.12.0")
    refused(frozen, capsys, check(frozen), f"python: frozen {now}, now 3.12.0")


def test_a_real_python_gives_its_version(frozen, tmp_path, monkeypatch):
    python_on_path(monkeypatch, tmp_path / "bin", f'exec "{sys.executable}" "$@"')
    assert freeze.python_version(frozen) == freeze.platform.python_version()


def test_this_command_must_run_the_simulators_python(frozen, capsys, monkeypatch):
    now = freeze.platform.python_version()
    monkeypatch.setattr(freeze.platform, "python_version", lambda: "3.12.0")
    refused(frozen, capsys, check(frozen), f"the simulator runs Python {now}, but this command runs 3.12.0")


@pytest.mark.parametrize("line, reason", [("exit 1", "python3 does not run"), (None, "cannot find python3")])
def test_a_python_that_does_not_run_fails(ready, frozen, tmp_path, capsys, monkeypatch, line, reason):
    if line:
        python_on_path(monkeypatch, tmp_path / "bin", line)
    else:
        (tmp_path / "bin").mkdir()
        (tmp_path / "bin/git").symlink_to(shutil.which("git"))
        monkeypatch.setenv("PATH", str(tmp_path / "bin"))
    for status in (write(ready), check(frozen)):
        assert status == 1
    lines = capsys.readouterr().out.splitlines()
    assert len(lines) == 2 and all(line.startswith("python: ") and reason in line for line in lines)


def test_the_train_file_must_be_the_frozen_one(frozen, tmp_path, capsys):
    generate.main(["train", "--seed", "1", "--per-type", "4"], tmp_path)
    file = tmp_path / "train.jsonl"
    assert freeze.main(["check", "--train", str(file)], frozen, SMALL) == 0
    assert capsys.readouterr().out == HOLDS
    generate.main(["train", "--seed", "2", "--per-type", "4"], tmp_path)
    for spoil in (lambda: None, file.unlink):
        spoil()
        status, lines = (
            freeze.main(["check", "--train", str(file)], frozen, SMALL),
            capsys.readouterr().out.splitlines(),
        )
        assert status == 1 and len(lines) == 1
        assert re.fullmatch(rf"--train {re.escape(str(file))}: frozen {SHA}, now .+", lines[0])


def test_the_freeze_must_be_in_head(ready, frozen, capsys):
    refused(ready, capsys, check(ready), f"{freeze.FREEZE} is missing")
    assert write(ready) == 0
    capsys.readouterr()
    refused(ready, capsys, check(ready), f"{freeze.FREEZE} is not in HEAD")
    git(ready, "add", "-A")
    refused(ready, capsys, check(ready), f"{freeze.FREEZE} is not in HEAD")

    edit(frozen, freeze.FREEZE, "Do not edit it", "Edit it")
    changed = f"{freeze.FREEZE} differs from HEAD"
    refused(
        frozen,
        capsys,
        check(frozen),
        changed,
        f"{freeze.FREEZE} has the right entries but not the bytes that write gives",
    )
    (frozen / freeze.FREEZE).unlink()
    refused(frozen, capsys, check(frozen), f"{freeze.FREEZE} is missing")


def test_unreadable_freeze_or_no_repository(frozen, capsys):
    (frozen / freeze.FREEZE).write_text("format = [", encoding="utf-8")
    status, lines = check(frozen), capsys.readouterr().out.splitlines()
    assert status == 1 and len(lines) == 2 and lines[1].startswith(f"{freeze.FREEZE}: ")
    shutil.rmtree(frozen / ".git")
    with pytest.raises(SystemExit, match="git cat-file cannot read the repository"):
        check(frozen)


def test_runs_isolated(ready):
    """The real command, with a repository of its own and no freeze, so it draws nothing."""
    command = [sys.executable, "-I", ready / "habitats/economy/freeze.py", "check"]
    done = subprocess.run(command, capture_output=True, text=True, timeout=60, cwd=ready.parent)
    assert (done.returncode, done.stdout, done.stderr) == (1, f"{freeze.FREEZE} is missing\n", "")


@pytest.mark.parametrize(
    "name, data",
    [
        *((name, data) for name in FILES[4:5] + FILES[9:11] for data in (None, b"\xff", b"= [")),
        ("habitats/economy/numbers.json", b"{}"),
        ("examples/economy.toml", b""),
        ("examples/economy.toml", b'[thrive]\nbaseline = "none.toml"\n'),
    ],
)
def test_a_file_that_stops_the_import_is_named(ready, name, data):
    if data is None:
        (ready / name).unlink()
    else:
        (ready / name).write_bytes(data)
    command = [sys.executable, "-I", ready / "habitats/economy/freeze.py", "check"]
    done = subprocess.run(command, capture_output=True, text=True, timeout=60)
    assert (done.returncode, done.stderr) == (1, "")
    assert done.stdout.startswith(f"{name} cannot be used: ") and done.stdout.count("\n") == 1


# compare


def compare(root, *arguments):
    return freeze.main(["compare", *map(str, arguments)], root, SMALL)


def test_compare_on_scratch_players(frozen, tmp_path, capsys, monkeypatch):
    file = tmp_path / "one.toml"
    file.write_text("workers.1.rate_step = 11\nworkers.1.cost_step = 20\nworkers.2.cost_step = 0\n", encoding="utf-8")
    asked, draw = [], generate.players
    monkeypatch.setattr(generate, "players", lambda name, *rest: asked.append(name) or draw(name, *rest))
    shown = []
    for workers in (1, 1, 2):
        assert compare(frozen, "--scratch-seed", 3, "--genome", f"best={file}", "--workers", workers) == 0
        shown.append(capsys.readouterr().out)
    assert shown[0] == shown[1] == shown[2]
    assert set(asked) == {"scratch"}

    text = shown[0].replace("\n  ", " ")
    lines = text.splitlines()
    assert lines[0] == "info: scratch seed 3, 3 players per type, the frozen scratch set"
    assert [line.split(":")[1].strip() for line in lines[1:]] == ["baseline", "heuristic", "best"]
    lab = freeze.Scratch(map, 3, 3)
    genomes = [pilot.BASELINE, pilot.shifted([10, 0, 0, 0]), pilot.read(file.read_text())]
    for line, genome in zip(lines[1:], genomes, strict=True):
        rows = lab.rows(genome, "scratch")
        longest, missed, changed = pilot.values(genome, rows)
        assert f" score {lab.gain(genome, rows, 'scratch'):+.4f}, " in line
        assert f"longest_wait_share {longest:.6g}, unlocks_missed {missed:.6g}, " in line
        assert f"changes_from_published {changed}, lowest_type_share_with_5_unlocks " in line
    assert "score +0.0000, gates pass" in lines[1]
    assert "changes_from_published 8," in lines[2]
    assert "gates in_tier_order," in lines[3]

    assert compare(frozen, "--scratch-seed", 4) == 0
    assert capsys.readouterr().out.startswith("info: scratch seed 4, 3 players per type, not the frozen scratch set\n")


def test_compare_needs_the_freeze(ready, frozen, capsys):
    refused(ready, capsys, compare(ready, "--scratch-seed", 3), f"{freeze.FREEZE} is missing")
    edit(frozen, freeze.FREEZE, '"workers.3.cost_step" = 20', '"workers.3.cost_step" = 19')
    commit(frozen)
    reason = "heuristic workers.3.cost_step: frozen 19, now 20"
    refused(frozen, capsys, compare(frozen, "--scratch-seed", 3), reason)


@pytest.mark.parametrize(
    "arguments, reason",
    [
        ([], "required"),
        (["--scratch-seed", "-1"], "invalid"),
        (["--scratch-seed", "3", "--promotion-seed", "3"], "unrecognized"),
        (["--scratch-seed", "3", "--workers", "0"], "at least 1"),
        (["--scratch-seed", "3", "--genome", "a={file}", "--genome", "a={file}"], "each NAME new"),
        (["--scratch-seed", "3", "--genome", "heuristic={file}"], "each NAME new"),
        (["--scratch-seed", "3", "--genome", "a"], "expected NAME=FILE"),
        (["--scratch-seed", "3", "--genome", "a={file}.none"], "No such file"),
    ],
)
def test_compare_refuses(frozen, tmp_path, capsys, arguments, reason):
    file = tmp_path / "one.toml"
    file.write_text("workers.1.rate_step = 11\n", encoding="utf-8")
    with pytest.raises(SystemExit) as stopped:
        compare(frozen, *(argument.format(file=file) for argument in arguments))
    assert stopped.value.code == 2 and reason in capsys.readouterr().err
