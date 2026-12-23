"""The economy's freeze: python3 -I habitats/economy/freeze.py write|check|compare (AC-M1-38, RFC 0002 §10, D-68).

`write` records every design input in FREEZE.toml. `check` passes only while HEAD holds that file and every input still
matches. `compare` scores genomes on scratch players. The promotion set stays in memory, and no player is printed.
"""

import argparse
import json
import platform
import re
import shutil
import subprocess
import sys
import tomllib
from collections.abc import Callable
from concurrent.futures import ProcessPoolExecutor
from decimal import Decimal
from hashlib import sha256
from itertools import combinations
from os import environ
from pathlib import Path

here = Path(__file__).resolve().parent
sys.path[:0] = [str(here), str(here.parents[1] / "sdk/python")]

FREEZE = "habitats/economy/FREEZE.toml"
SIMULATOR = "habitats/economy.sim.toml"
SETUP = "examples/economy.toml"
BASELINE = "examples/baseline_economy.toml"
NUMBERS = "habitats/economy/numbers.json"
LOG = "habitats/economy/pilot.md"
# Frozen besides the simulator file, its two lists and the SDK.
OTHERS = [
    SETUP,
    BASELINE,
    NUMBERS,
    "templates/number-tuning/template.toml",
    "habitats/economy/generate.py",
    "habitats/economy/pilot.py",
    LOG,
    "habitats/economy/freeze.py",
    "habitats/economy/LICENSE-particle-clicker",
]
FAULTS = (OSError, ValueError, LookupError, TypeError, AttributeError)

import generate  # noqa: E402
from sporo_sim import decode_seed  # noqa: E402

# These modules read the data files as they load. A bad file must be named, not end in a traceback.
loading = NUMBERS
try:
    import economy  # noqa: F401
    from published import GENES

    loading = BASELINE
    tomllib.loads((here.parents[1] / BASELINE).read_text(encoding="utf-8"))
    loading = SETUP
    import pilot
except (*FAULTS, StopIteration) as fault:
    reason = fault.strerror if isinstance(fault, OSError) else fault
    print(f"{loading} cannot be used: {type(fault).__name__}: {reason}")
    sys.exit(1)

SETS = list(generate.PER_TYPE)
ROWS = [*pilot.IF_NOT, "Bytes"]  # of the pilot table
IMPORTABLE = (".py", ".pyc", ".so", ".pyd")


class Broken(str):
    """Why an entry has no value now. The type keeps it from equal text in a frozen entry."""


def derived(make: Callable) -> object:
    """A changed input may no longer parse. That is a mismatch to name, not a crash."""
    try:
        return make()
    except FAULTS as fault:
        return Broken(f"{type(fault).__name__}: {fault}")


# What the inputs say


def text(root: Path, name: str) -> str:
    try:
        return (root / name).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as fault:
        raise ValueError(f"{name} cannot be read") from fault


def toml(root: Path, name: str) -> dict:
    try:
        return tomllib.loads(text(root, name))
    except tomllib.TOMLDecodeError as fault:
        raise ValueError(f"{name}: {fault}") from fault


def names(root: Path) -> list[str]:
    """The frozen files. The SDK's modules all load with `import sporo_sim`."""
    manifest = toml(root, SIMULATOR)
    listed = [f"habitats/{name}" for group in ("simulator", "judging") for name in manifest[group]["files"]]
    sdk = sorted(path.relative_to(root).as_posix() for path in (root / "sdk/python/sporo_sim").rglob("*.py"))
    return list(dict.fromkeys([SIMULATOR, *listed, *sdk, *OTHERS]))


def strays(root: Path, files: list[str]) -> list[str]:
    """Modules that Python could load from the simulator's two path entries, and that no hash covers."""
    found = []
    for folder in ("habitats/economy", "sdk/python"):
        for path in (root / folder).glob("*"):
            # A folder without __init__ never hides another module.
            inside = [child.name for child in path.glob("__init__.*")] if path.is_dir() else [path.name]
            if path != root / "sdk/python/sporo_sim" and any(name.endswith(IMPORTABLE) for name in inside):
                found.append(path)
    # `names` lists the sources of the SDK.
    for path in (root / "sdk/python/sporo_sim").rglob("*"):
        if path.name.endswith(IMPORTABLE[1:]) and path.parent.name != "__pycache__":
            found.append(path)
    unlisted = sorted({path.relative_to(root).as_posix() for path in found} - set(files))
    return [f"{name} can be imported but is not frozen" for name in unlisted]


def python_version(root: Path) -> str:
    """The exact version of the Python that the engine starts: found on PATH, with an empty environment."""
    program = toml(root, SIMULATOR)["command"][0].replace("{dir}", str(root / "habitats"))
    found = root / "habitats" / program if "/" in program else shutil.which(program, path=environ.get("PATH", ""))
    if not found:
        raise ValueError(f"cannot find {program}")
    command = [str(found), "-I", "-B", "-c", "import platform; print(platform.python_version())"]
    try:
        done = subprocess.run(command, stdout=subprocess.PIPE, env={}, timeout=60, check=True)
    except (OSError, subprocess.SubprocessError) as fault:
        raise ValueError(f"{program} does not run: {type(fault).__name__}") from fault
    return done.stdout.decode().strip()


def python_problems(now: dict) -> list[str]:
    running = platform.python_version()
    if isinstance(now["python"], Broken) or now["python"] == running:
        return []
    return [f"the simulator runs Python {now['python']}, but this command runs {running}"]


def file_hash(root: Path, name: str) -> str:
    return sha256((root / name).read_bytes()).hexdigest()


def commit(root: Path) -> str:
    found = json.loads(text(root, NUMBERS))["commit"]
    if not re.fullmatch("[0-9a-f]{40}", found):
        raise ValueError(f"{NUMBERS} holds no commit")
    return found


def logged(root: Path, pattern: str) -> tuple | str:
    """The one line of the pilot's log that fits. The log wraps a long line and indents the rest by two spaces."""
    found = re.findall(f"^{pattern}$", text(root, LOG).replace("\n  ", " "), re.M)
    if len(found) != 1:
        raise ValueError(f"{LOG} has {len(found)} lines like {pattern}")
    return found[0]


def noise(root: Path) -> tuple[str, str]:
    """Sigma and delta."""
    return logged(root, r"info: sigma (\d+\.\d+), delta (\d+\.\d+)")


def heuristic(root: Path) -> dict[str, int]:
    """The genes that the heuristic changes, by path."""
    tables = {gene: table for table, genes in GENES.items() for gene in genes.values()}
    changes = {}
    for change in logged(root, "Genome: (.+)").split(", "):
        gene, tier, step = re.fullmatch(r"(\w+)\.(\d+)=(\d+)", change).groups()
        changes[f"{tables[gene]}.{tier}.{gene}"] = int(step)
    pilot.placed(changes)
    return changes


def candidates(root: Path) -> int:
    """How many the search makes: each niche has its own population in each season."""
    setup = toml(root, SETUP)
    niches = toml(root, SIMULATOR)["units"]["tags"][setup["niches"]["by"]] if "niches" in setup else [""]
    return setup["run"]["seasons"] * setup["thrive"]["population"] * len(niches)


def promotion_size(root: Path, sizes: dict) -> int:
    """Players of each type, by the pilot's sigma."""
    usual, larger = sizes["promotion"]
    return larger if Decimal(noise(root)[0]) > 1 else usual


def pilot_problems(root: Path) -> list[str]:
    lines = [line.strip() for line in text(root, LOG).splitlines() if line.lstrip().startswith("|")]
    if lines[:1] != [pilot.HEADER] or not re.fullmatch(r"\|(-+\|){4}", "".join(lines[1:2])):
        return [f"{LOG}: the table must start with {pilot.HEADER} and a row of dashes"]
    rows = [[cell.strip() for cell in line.split("|")[1:-1]] for line in lines[2:]]
    if sorted(row[0] for row in rows if len(row) == 4) != sorted(ROWS) or len(rows) != len(ROWS):
        return [f"{LOG}: the table must have the rows {', '.join(ROWS)}, once each, with 4 cells"]
    return [f"{LOG}: the row {row[0]} is {row[1]}" for row in rows if row[1] != "pass"]


# The document


def inputs(root: Path, random_seed: object) -> dict:
    """Every entry but the sets, which need the promotion players."""
    listed = derived(lambda: names(root))
    return {
        "format": 1,
        "game_commit": derived(lambda: commit(root)),
        "python": derived(lambda: python_version(root)),
        "sigma": derived(lambda: noise(root)[0]),
        "delta": derived(lambda: noise(root)[1]),
        "random": {"count": derived(lambda: candidates(root)), "seed": seed_entry(random_seed)},
        "heuristic": derived(lambda: heuristic(root)),
        "files": listed
        if isinstance(listed, Broken)
        else {name: derived(lambda name=name: file_hash(root, name)) for name in listed},
    }


def seed_entry(seed: object) -> str:
    return derived(lambda: str(decode_seed(seed)))


def draw(root: Path, seeds: dict[str, object], sizes: dict) -> tuple[dict, list[str]]:
    """The entries of the sets, and the pairs that share a player."""
    entries, players = {}, {}
    for name in SETS:
        per_type = derived(lambda name=name: promotion_size(root, sizes) if name == "promotion" else sizes[name][0])
        entry = {"seed": seed_entry(seeds[name]), "per_type": per_type}
        if bad := next((value for value in entry.values() if isinstance(value, Broken)), None):
            digest = bad
        else:
            rows = generate.players(name, int(entry["seed"]), per_type)
            players[name] = {row["case"] for row in rows}
            digest = sha256(generate.jsonl(rows)).hexdigest()
        entries[name] = {**entry, "sha256": digest}
    shared = [(a, b, len(players[a] & players[b])) for a, b in combinations(players, 2)]
    return entries, [f"sets {a} and {b} share players: {count}" for a, b, count in shared if count]


def render(table: dict, path: tuple = ()) -> str:
    """TOML in the order of the keys."""

    def key(name: str) -> str:
        return name if re.fullmatch(r"[\w-]+", name) else json.dumps(name)

    lines = [f"{key(name)} = {json.dumps(value)}\n" for name, value in table.items() if not isinstance(value, dict)]
    if path and lines:
        lines.insert(0, f"\n[{'.'.join(map(key, path))}]\n")
    return "".join(lines) + "".join(
        render(value, (*path, name)) for name, value in table.items() if isinstance(value, dict)
    )


def document(entries: dict) -> bytes:
    return ("# Written by freeze.py. Do not edit it: a change needs a new freeze.\n" + render(entries)).encode()


# Git


def git(root: Path, *arguments: str, given: bytes = b"") -> bytes:
    # A hook's GIT_DIR would name another repository.
    env = {name: value for name, value in environ.items() if not name.startswith("GIT_")}
    command = ["git", "-C", str(root), *arguments]
    try:
        return subprocess.run(command, input=given, stdout=subprocess.PIPE, env=env, timeout=60, check=True).stdout
    except (OSError, subprocess.SubprocessError) as fault:
        raise SystemExit(f"git {arguments[0]} cannot read the repository: {type(fault).__name__}") from fault


def blobs(root: Path, objects: list[str]) -> list[bytes | None]:
    """The bytes of each object, or None."""
    out = git(root, "cat-file", "--batch", given="".join(f"{name}\n" for name in objects).encode())
    found = []
    for _ in objects:
        head, _, out = out.partition(b"\n")
        if head.endswith(b" missing"):
            found.append(None)
            continue
        size = int(head.split()[-1])
        found.append(out[:size])
        out = out[size + 1 :]
    return found


def uncommitted(root: Path, files: list[str]) -> list[str]:
    """The files that HEAD does not hold as they are here."""
    head = dict(zip(files, blobs(root, [f"HEAD:./{name}" for name in files]), strict=True))
    return [
        f"{name} is not in HEAD" if head[name] is None else f"{name} differs from HEAD"
        for name in files
        if not (root / name).is_file() or head[name] != (root / name).read_bytes()
    ]


def spent(root: Path, seed: str) -> list[str]:
    """A promotion seed serves one freeze (D-60). Every FREEZE.toml of every branch counts, deleted ones too."""
    if git(root, "rev-parse", "--is-shallow-repository").strip() != b"false":
        return ["the clone is shallow, so an earlier freeze may be hidden; run git fetch --unshallow"]
    options = ["--full-history", "-m", "--root", "--format=", "--raw", "--no-abbrev", "--no-renames"]
    log = git(root, "log", "HEAD", "--all", *options, "--", ":(top,glob)**/FREEZE.toml").decode()
    # A line is `:mode mode old new status`, a tab and the path. Zeros stand for no file.
    objects = {name for line in log.splitlines() if line.startswith(":") for name in line.split()[2:4]}
    for data in blobs(root, sorted(name for name in objects if name.strip("0"))):
        old = (data or b"").decode(errors="replace")
        try:
            used = str(tomllib.loads(old)["sets"]["promotion"]["seed"]) == seed
        except FAULTS:  # a damaged file still spent its seed
            used = re.search(rf"(?<!\d){seed}(?!\d)", old)
        if used:
            return [f"--promotion-seed {seed} is in an earlier freeze, so its set is spent (D-60)"]
    return []


# The commands


def mismatches(frozen: dict, now: dict) -> list[str]:
    """Each entry that differs, is missing or is extra."""
    then, found = pilot.flat(frozen), pilot.flat(now)
    problems = []
    for path in dict.fromkeys([*found, *then]):
        if any(isinstance(found.get(path[:n]), Broken) for n in range(1, len(path))):
            continue  # its table is named once
        old, new = then.get(path), found.get(path)
        if old != new or type(old) is not type(new):
            shown = ["missing" if value is None else value for value in (old, new)]
            problems.append(f"{' '.join(path)}: frozen {shown[0]}, now {shown[1]}")
    return problems


def write(root: Path, args: argparse.Namespace, sizes: dict) -> list[str]:
    """What stops the freeze. Without any, the file is written. The promotion set is drawn last."""
    if (root / FREEZE).exists():
        return [f"{FREEZE} already exists"]
    now = inputs(root, str(args.random_seed))
    problems = [f"{' '.join(path)}: {value}" for path, value in pilot.flat(now).items() if isinstance(value, Broken)]
    if problems:
        return problems
    files = list(now["files"])
    problems = pilot_problems(root) + uncommitted(root, files) + strays(root, files)
    problems += python_problems(now) + spent(root, str(args.promotion_seed))
    given = {"sigma": args.sigma, "delta": args.delta, "count": args.count, "per-type": args.per_type}
    needed = {
        "sigma": now["sigma"],
        "delta": now["delta"],
        "count": now["random"]["count"],
        "per-type": promotion_size(root, sizes),
    }
    problems += [
        f"--{name} is {given[name]} and must be {needed[name]}" for name in given if given[name] != needed[name]
    ]
    if problems:
        return problems
    now["sets"], problems = draw(root, {name: str(getattr(args, f"{name}_seed")) for name in SETS}, sizes)
    if not problems:
        with (root / FREEZE).open("xb") as file:
            file.write(document(now))
    return problems


def check(root: Path, sizes: dict, sets: bool = True, train: Path | None = None) -> tuple[list[str], dict]:
    """What no longer matches, and the frozen document. `compare` leaves the sets out. `train` is the file that the
    search imports."""
    if not (root / FREEZE).is_file():
        return [f"{FREEZE} is missing"], {}
    problems = uncommitted(root, [FREEZE])
    try:
        frozen = toml(root, FREEZE)
    except ValueError as fault:
        return [*problems, str(fault)], {}

    def entry(*path: str) -> object:
        value = frozen
        for key in path:
            value = value.get(key) if isinstance(value, dict) else None
        return value

    now = inputs(root, entry("random", "seed"))
    if not isinstance(now["files"], Broken):
        problems += uncommitted(root, list(now["files"])) + strays(root, list(now["files"]))
    problems += python_problems(now)
    if train:
        wanted, digest = entry("sets", "train", "sha256"), derived(lambda: sha256(train.read_bytes()).hexdigest())
        if digest != wanted:
            problems.append(f"--train {train}: frozen {wanted}, now {digest}")
    if sets:
        now["sets"], shared = draw(root, {name: entry("sets", name, "seed") for name in SETS}, sizes)
        problems += shared
    differ = mismatches(frozen if sets else {key: value for key, value in frozen.items() if key != "sets"}, now)
    # Comments, order and empty tables too.
    if sets and not differ and (root / FREEZE).read_bytes() != document(now):
        differ = [f"{FREEZE} has the right entries but not the bytes that write gives"]
    unfit = derived(lambda: pilot_problems(root))
    return problems + differ + ([unfit] if isinstance(unfit, Broken) else unfit), frozen


class Scratch(pilot.Lab):
    """Scratch players only: no other set can be asked for."""

    def __init__(self, run: Callable, seed: int, per_type: int):
        self.run, self.players = run, {"scratch": generate.players("scratch", seed, per_type)}


def compare(lab: Scratch, genomes: dict[str, dict]) -> None:
    """The raw measures, the whole score and the first gate that refuses."""
    asked = [
        line["measure"] for line in [*(line for _, line in pilot.LINES), *pilot.THRIVE["must"]] if "measure" in line
    ]
    for name, genome in genomes.items():
        rows = lab.rows(genome, "scratch")
        raw = ", ".join(f"{measure} {pilot.measured(measure, genome, rows):.6g}" for measure in dict.fromkeys(asked))
        gate = pilot.failed_check(genome) or pilot.failed_threshold(genome, rows)
        pilot.say(f"info: {name}: score {lab.gain(genome, rows, 'scratch'):+.4f}, gates {gate or 'pass'}, {raw}")


def named(given: str) -> tuple[str, dict]:
    name, _, file = given.partition("=")
    if not re.fullmatch(r"[\w.-]+", name) or not file:
        raise argparse.ArgumentTypeError("expected NAME=FILE")
    try:
        return name, pilot.read(Path(file).read_text(encoding="utf-8"))
    except FAULTS as fault:
        raise argparse.ArgumentTypeError(f"{name}: {fault}") from fault


def main(argv: list[str] | None = None, root: Path = here.parents[1], sizes: dict = generate.PER_TYPE) -> int:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    writer = commands.add_parser("write", help="record every input in a new FREEZE.toml")
    for name in [*SETS, "random"]:
        writer.add_argument(f"--{name}-seed", type=decode_seed, required=True)
    writer.add_argument("--count", type=int, required=True, help="random genomes: the search's number of candidates")
    writer.add_argument("--sigma", required=True, help="as the pilot's log prints it")
    writer.add_argument("--delta", required=True, help="as the pilot's log prints it")
    writer.add_argument(
        "--per-type", type=int, choices=sizes["promotion"], default=sizes["promotion"][0], help="promotion players"
    )
    checker = commands.add_parser("check", help="exit 0 only when HEAD holds the freeze and every input matches")
    checker.add_argument("--train", type=Path, metavar="FILE", help="the train file that the search will import")
    scorer = commands.add_parser(
        "compare", help="score the baseline, the heuristic and given genomes on scratch players"
    )
    scorer.add_argument("--scratch-seed", type=decode_seed, required=True)
    scorer.add_argument("--genome", type=named, action="append", default=[], metavar="NAME=FILE")
    scorer.add_argument("--workers", type=int, default=1, help="processes; the numbers never depend on it")
    args = parser.parse_args(argv)
    if args.command == "write":
        problems = write(root, args, sizes)
        print("\n".join(problems) or f"wrote {FREEZE}; commit it, then run check")
        return 1 if problems else 0
    if args.command == "check":
        problems, _ = check(root, sizes, train=args.train)
        print("\n".join(problems) or "the freeze holds")
        return 1 if problems else 0
    genomes = dict(args.genome)
    if args.workers < 1 or len(genomes) < len(args.genome) or genomes.keys() & {"baseline", "heuristic"}:
        parser.error("--workers must be at least 1, and each NAME new and not baseline or heuristic")
    problems, frozen = check(root, sizes, sets=False)
    if problems:
        print("\n".join(problems))
        return 1
    genomes = {"baseline": pilot.BASELINE, "heuristic": pilot.placed(frozen["heuristic"]), **genomes}
    per_type = sizes["scratch"][0]
    same = "the" if str(args.scratch_seed) == pilot.flat(frozen).get(("sets", "scratch", "seed")) else "not the"
    pilot.say(f"info: scratch seed {args.scratch_seed}, {per_type} players per type, {same} frozen scratch set")
    if args.workers == 1:
        compare(Scratch(map, args.scratch_seed, per_type), genomes)
    else:
        with ProcessPoolExecutor(args.workers) as pool:
            compare(Scratch(pool.map, args.scratch_seed, per_type), genomes)
    return 0


if __name__ == "__main__":
    sys.exit(main())
