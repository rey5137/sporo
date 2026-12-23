"""The pilot and the two comparators: python3 -I habitats/economy/pilot.py CHECK [--workers N] (RFC 0002 §10, D-88).

Train and tuning players only (INV-2), and no search. Only `time` reads a clock. The exit status is 1 when a row of
the pilot table fails. A line marked `info` has no limit.
"""

import argparse
import math
import os
import re
import statistics
import sys
import textwrap
import time
import tomllib
from collections.abc import Callable, Iterator
from concurrent.futures import ProcessPoolExecutor
from functools import cache
from hashlib import sha256
from pathlib import Path

here = Path(__file__).resolve().parent
root = here.parents[1]
sys.path[:0] = [str(here), str(root / "sdk/python")]

import economy  # noqa: E402
import generate  # noqa: E402
import measures  # noqa: E402, F401
from published import GENES, NO_CHANGE, PUBLISHED  # noqa: E402
from sporo_sim import Rng, canonical_json  # noqa: E402
from sporo_sim.protocol import _handlers as REGISTERED  # noqa: E402, N812

SETUP = tomllib.loads((root / "examples/economy.toml").read_text(encoding="utf-8"))
THRIVE = SETUP["thrive"]
BASELINE = tomllib.loads((root / THRIVE["baseline"]).read_text(encoding="utf-8"))
LINES = [(way, line) for way in ("less", "more") for line in THRIVE.get(way, [])]
# One gene family is one gene over all the tiers of its table.
FAMILIES = [
    (next(table for table, genes in GENES.items() if gene["name"] in genes.values()), gene["name"], gene)
    for gene in SETUP["seed"]["genes"]
]
SIZES = {"train": 1000, "tuning": 300}  # players of each type, both from seed 1 as in the README
SET_SEED = 1
UNLOCKS = [f"{table} {tier}" for table in ("research", "workers") for tier in range(1, len(PUBLISHED[table]) + 1)]
MINIMUM_GAIN = 0.05
NEAR_ROWS = 5  # genomes for sigma
RESAMPLES = 1000
FIT_GENOMES = 30
IMPROVED = 10
MOST_DRAWS = 400  # a gate that refuses nearly all draws must end the pilot, not hang it
ROUNDS = 2
MOST_EVALUATIONS = 80
SHIFTS = [sign * size for size in (2, 4, 6, 8, 10) for sign in (-1, 1)]
HEADER = "| Row of §10 | Result | Numbers | If not |"
IF_NOT = {
    "Time": "fewer days, or 500 train players per type",
    "Reach": "change the days, fix dead tiers",
    "Headroom": "change the goals, at most twice, logged in D-88",
    "Fit": "enlarge train",
    "Gate": "move the gate",
}


class OutOfDraws(Exception):
    """The gates refuse so many draws that a check cannot have its genomes."""


def stream(purpose: str, seed: int) -> Rng:
    """A stream that no player set shares."""
    return Rng(sha256(b"economy/pilot/v1\0" + purpose.encode() + b"\0" + seed.to_bytes(8)).digest())


# The score and the gates


def measured(name: str, genome: dict, rows: list[dict]) -> float:
    if name in REGISTERED["measure_output"]:
        return REGISTERED["measure_output"][name](genome, BASELINE)
    return REGISTERED["measure"][name](rows)


def values(genome: dict, rows: list[dict]) -> list[float]:
    """One value for each score line."""
    return [measured(line["measure"], genome, rows) for _, line in LINES]


def score(base: list[float], found: list[float]) -> float:
    """D-32: the weighted mean of the gains over the baseline."""
    total = weights = 0.0
    for (way, line), before, now in zip(LINES, base, found, strict=True):
        if before < 0 or (before == 0) != ("scale" in line):
            raise ValueError(
                f"{line['measure']}: a baseline of {before} with{'' if 'scale' in line else 'out'} a scale"
            )
        n = now / before if before else 1 + now / line["scale"]
        total += line["weight"] * (1 - n if way == "less" else n - 1)
        weights += line["weight"]
    return total / weights


def failed_check(genome: dict) -> str | None:
    """The first check that refuses a genome. No player is needed."""
    for line in THRIVE["must"]:
        if "check" in line:
            params = {key: value for key, value in line.items() if key != "check"}
            if not REGISTERED["check"][line["check"]](genome, BASELINE, params)["pass"]:
                return line["check"]
    return None


def failed_threshold(genome: dict, rows: list[dict]) -> str | None:
    for line in THRIVE["must"]:
        if "measure" in line:
            value = measured(line["measure"], genome, rows)
            if not line.get("at_least", -math.inf) <= value <= line.get("at_most", math.inf):
                return line["measure"]
    return None


# Genomes


def changed(changes: Callable[[str, str, str, dict], int]) -> dict:
    """The baseline with every gene of the setup replaced. A tier that the baseline leaves out stays out."""
    genome = {table: {tier: dict(genes) for tier, genes in tiers.items()} for table, tiers in BASELINE.items()}
    for table, name, gene in FAMILIES:
        for tier in genome[table]:
            genome[table][tier][name] = changes(table, tier, name, gene)
    return genome


def shifted(shifts: list[int]) -> dict:
    """One shared shift for each family, held inside the gene's range."""
    by_name = {name: shift for (_, name, _), shift in zip(FAMILIES, shifts, strict=True)}
    return changed(lambda table, tier, name, gene: min(max(NO_CHANGE + by_name[name], gene["min"]), gene["max"]))


def near(rng: Rng) -> dict:
    """1 to 6 genes of the baseline moved by 1 to 10 steps."""
    places = [(table, tier, name) for table, name, _ in FAMILIES for tier in BASELINE[table]]
    rng.shuffle(places)
    moved = {place: (1 + rng.below(10)) * (1 - 2 * rng.below(2)) for place in places[: 1 + rng.below(6)]}
    return changed(lambda table, tier, name, gene: NO_CHANGE + moved.get((table, tier, name), 0))


def uniform(rng: Rng) -> dict:
    return changed(lambda table, tier, name, gene: gene["min"] + rng.below(gene["max"] - gene["min"] + 1))


def moves(genome: dict) -> str:
    """The changed genes, each with its tier and its new step. The baseline has 10."""
    found = [
        f"{name}.{tier}={step}"
        for table, name, _ in FAMILIES
        for tier in genome[table]
        if (step := genome[table][tier][name]) != BASELINE[table][tier][name]
    ]
    return ", ".join(found) or "no change"


def flat(table: dict, above: tuple = ()) -> dict[tuple, object]:
    """Each value of nested tables under its path of keys."""
    found = {}
    for key, value in table.items():
        found |= flat(value, (*above, key)) if isinstance(value, dict) else {(*above, key): value}
    return found


def placed(changes: dict[str, int]) -> dict:
    """The baseline with the genes at paths such as workers.1.cost_step set."""
    genome = changed(lambda table, tier, name, gene: BASELINE[table][tier][name])
    genes = {f"{table}.{tier}.{name}": gene for table, name, gene in FAMILIES for tier in genome[table]}
    for path, value in changes.items():
        if path not in genes:
            raise ValueError(f"{path} is not a gene of the setup")
        if type(value) is not int or not genes[path]["min"] <= value <= genes[path]["max"]:
            raise ValueError(f"{path} must be an integer from {genes[path]['min']} to {genes[path]['max']}")
        table, tier, name = path.split(".")
        genome[table][tier][name] = value
    return genome


def written(genome: dict) -> str:
    """Every gene as one line of TOML. `read` gives the same genome back."""
    return "".join(
        f"{table}.{tier}.{name} = {genome[table][tier][name]}\n"
        for table, name, _ in FAMILIES
        for tier in genome[table]
    )


def read(text: str) -> dict:
    """A genome from path lines as in `written`, or from the output of `sporo why CANDIDATE`. A gene that the text
    leaves out keeps its baseline value, as in `sporo why`."""
    if not text.startswith("candidate "):
        genes = flat(tomllib.loads(text))
        changes = {".".join(path): value for path, value in genes.items()}
        if not changes:
            raise ValueError("no gene in the file")
        if len(changes) < len(genes):
            raise ValueError("a gene is in the file twice, once with a quoted key")
        return placed(changes)
    rules = re.findall(r"^rule (\S+) baseline (\d+) value (\d+)(?: from .*)?$", text, re.M)
    others = re.findall(r"^(\d+) other rules keep the baseline value$", text, re.M)
    if len(others) != 1:
        raise ValueError("not the whole output of `sporo why CANDIDATE`; with a PATH it leaves out other changed genes")
    changes = {path: int(value) for path, _, value in rules}
    if len(changes) + int(others[0]) != sum(len(BASELINE[table]) for table, _, _ in FAMILIES):
        raise ValueError("the rules of `sporo why` are not the genes of the setup")
    genome = placed(changes)
    for path, before, _ in rules:
        table, tier, name = path.split(".")
        if int(before) != BASELINE[table][tier][name]:
            raise ValueError(f"{path} has baseline {before}, so the candidate is from another setup")
    return genome


def say(line: str) -> None:
    print(textwrap.fill(line, 118, subsequent_indent="  ", break_on_hyphens=False), flush=True)


# Work for one process


def play(job: tuple[dict, list[dict]]) -> list[dict]:
    """The results that `run.py` returns, for some players."""
    genome, players = job
    ends = [economy.play(genome, player["input"], int(player["seed"])) for player in players]
    return [{"open": end["open"], "unlocks": end["unlocks"]} for end in ends]


def resampled(job: tuple[dict, list[dict], list[dict], int, int]) -> list[float]:
    """The whole-score gain of paired resamples, drawn within each player type."""
    genome, base, rows, seed, count = job
    rng, strata = stream("bootstrap", seed), {}
    for index, (left, right) in enumerate(zip(base, rows, strict=True)):
        if left["unit"] != right["unit"]:
            raise ValueError("the two sides hold other players")
        strata.setdefault(left["tags"]["player_type"], []).append(index)
    gains = []
    for _ in range(count):
        picks = [group[rng.below(len(group))] for _, group in sorted(strata.items()) for _ in group]
        gains.append(score(values(BASELINE, [base[i] for i in picks]), values(genome, [rows[i] for i in picks])))
    return gains


class Lab:
    """The players, and what the baseline and the drawn genomes made of them. `run` maps jobs in order."""

    def __init__(self, run: Callable = map, sizes: dict[str, int] = SIZES):
        if list(sizes) != list(SIZES):
            raise ValueError("the pilot plays train and tuning players only")
        self.run, self.sizes = run, sizes
        self.players = {name: generate.players(name, SET_SEED, size) for name, size in sizes.items()}
        self.near = self._near()
        self.drawn = []

    def results(self, genome: dict, name: str) -> list[dict]:
        players = self.players[name]
        jobs = [(genome, players[i : i + 60]) for i in range(0, len(players), 60)]
        return [result for part in self.run(play, jobs) for result in part]

    def rows(self, genome: dict, name: str) -> list[dict]:
        """The table that the measures read."""
        cases = [
            {**player, "result": result}
            for player, result in zip(self.players[name], self.results(genome, name), strict=True)
        ]
        tags = {unit["id"]: unit["tags"] for case in cases for unit in case["units"]}
        return [{**row, "tags": tags[row["unit"]]} for row in REGISTERED["summarize"][""](cases)]

    @cache  # noqa: B019 -- one Lab lives as long as the command
    def base(self, name: str) -> list[dict]:
        return self.rows(BASELINE, name)

    def gain(self, genome: dict, rows: list[dict], name: str) -> float:
        return score(values(BASELINE, self.base(name)), values(genome, rows))

    def judge(self, genome: dict, name: str) -> tuple[str | None, list[dict] | None]:
        """The gate that refuses the genome, or None, and its rows when it was played."""
        if refused := failed_check(genome):
            return refused, None
        rows = self.rows(genome, name)
        return failed_threshold(genome, rows), rows

    def _near(self) -> Iterator[tuple[dict, str | None, list[dict] | None]]:
        rng = stream("near", 1)
        for _ in range(MOST_DRAWS):
            genome = near(rng)
            yield genome, *self.judge(genome, "train")

    def passing(self, count: int, improved: bool = False) -> tuple[list[tuple[dict, list[dict]]], str]:
        """The first genomes of the one stream that pass the gates on train, and what the draws came to."""
        found, refusals, position, worse = [], {}, 0, 0
        while len(found) < count:
            if position == len(self.drawn):
                if (draw := next(self.near, None)) is None:
                    raise OutOfDraws(f"only {len(found)} of {count} genomes in {MOST_DRAWS} draws")
                self.drawn.append(draw)
            genome, refused, rows = self.drawn[position]
            position += 1
            if refused:
                refusals[refused] = refusals.get(refused, 0) + 1
            elif improved and self.gain(genome, rows, "train") <= 0:
                worse += 1
            else:
                found.append((genome, rows))
        by_gate = ", ".join(f"{name} {n}" for name, n in sorted(refusals.items())) or "none"
        note = f"{position} draws, refused {sum(refusals.values())} ({by_gate})"
        return found, note + (f", passed without a gain {worse}" if improved else "")


# The checks. Each prints its numbers and returns the rows of the pilot table that it decides.


def verdict(row: str, passed: bool, shown: str) -> dict:
    return {row: (passed, shown)}


def check_time(lab: Lab) -> dict:
    players = lab.players["train"]
    spent = []
    for _ in range(3):
        start = time.process_time()
        play((BASELINE, players))
        spent.append(time.process_time() - start)
    best = min(spent) * 3000 / len(players)
    load = ", ".join(f"{n:.0f}" for n in os.getloadavg())
    say(f"CPU seconds for 3000 players on one worker: {', '.join(f'{s:.2f}' for s in spent)}. Load average {load}.")
    candidates = SETUP["run"]["seasons"] * THRIVE["population"] * len(generate.TRAITS)
    for size in (1000, 500):
        hours = candidates * size * len(generate.TRAITS) * best / 3000 / 3600
        say(f"info: search of {candidates} candidates on {size} train players per type: {hours:.1f} CPU hours")
    say("info: the search figure leaves out the engine's own work, and assumes that no candidate is refused or reused")
    return verdict("Time", best <= 10, f"{best:.2f} s, the least of 3")


def check_reach(lab: Lab) -> dict:
    results = lab.results(BASELINE, "tuning")
    counts, reached = {}, [0] * len(UNLOCKS)
    for player, result in zip(lab.players["tuning"], results, strict=True):
        got = [when is not None for when in result["unlocks"]]
        counts.setdefault(player["input"]["type"], []).append(sum(got))
        reached = [n + one for n, one in zip(reached, got, strict=True)]
    medians = {kind: statistics.median(found) for kind, found in counts.items()}
    say(f"Median first unlocks of {len(UNLOCKS)}: " + ", ".join(f"{kind} {n:g}" for kind, n in medians.items()))
    for table in ("research", "workers"):
        shares = [f"{n / len(results):.0%}" for name, n in zip(UNLOCKS, reached, strict=True) if name.startswith(table)]
        say(f"Tuning players that reach {table} 1 to {len(shares)}: {' '.join(shares)}")
    dead = [name for name, n in zip(UNLOCKS, reached, strict=True) if n < 0.1 * len(results)]
    say(f"Tiers under 10%: {', '.join(dead) or 'none'}")
    half = medians["clicker"] / len(UNLOCKS)
    shown = f"median clicker {half:.0%} of the unlocks (40% to 60% passes), {len(dead)} tiers under 10%"
    return verdict("Reach", 0.4 <= half <= 0.6 and not dead, shown)


def digest(lab: Lab) -> str:
    """The SHA-256 of the results of the first 100 tuning players of each type at the baseline, one a line."""
    kept = {}
    for player in lab.players["tuning"]:
        kept.setdefault(player["input"]["type"], []).append(player)
    players = [player for group in kept.values() for player in group[:100]]
    return sha256(b"".join(canonical_json(end) + b"\n" for end in play((BASELINE, players)))).hexdigest()


def check_bytes(lab: Lab) -> dict:
    say(f"SHA-256 of the results of 300 tuning players at the baseline: {digest(lab)}")
    say("info: tests/test_pilot.py pins it, so CI compares Linux and macOS")
    return {}


def check_noise(lab: Lab) -> dict:
    found, note = lab.passing(NEAR_ROWS)
    say(note)
    base = lab.base("train")
    jobs = [(genome, base, rows, index, RESAMPLES) for index, (genome, rows) in enumerate(found)]
    sigmas = []
    for (genome, rows), gains in zip(found, lab.run(resampled, jobs), strict=True):
        sigmas.append(math.sqrt(len(base)) * statistics.stdev(gains))
        say(f"score {lab.gain(genome, rows, 'train'):+.4f} sigma {sigmas[-1]:.3f}: {moves(genome)}")
    sigma = statistics.median(sigmas)
    say(f"info: sigma {sigma:.4f}, delta {MINIMUM_GAIN + 0.051 * sigma:.4f}")
    say(f"info: the promotion set holds {9000 if sigma > 1 else 3000} players")
    return {}


def search_shifts(judge: Callable[[list[int]], tuple[str | None, float]]) -> tuple[list[int], float, int, int]:
    """The best shifts, their score, how many genomes were judged and how many a gate refused. No genome is judged
    twice. A tie keeps the earlier one, so the smaller shift wins."""
    best, best_score = [0] * len(FAMILIES), 0.0
    judged, refusals = {tuple(best): 0.0}, 0
    for _ in range(ROUNDS):
        for family in range(len(FAMILIES)):
            start = best
            for shift in [0, *SHIFTS]:
                shifts = [*start[:family], shift, *start[family + 1 :]]
                if tuple(shifts) in judged or len(judged) == MOST_EVALUATIONS:
                    continue
                refused, gain = judge(shifts)
                judged[tuple(shifts)] = gain
                refusals += refused is not None
                if refused is None and gain > best_score:
                    best, best_score = shifts, gain
    return best, best_score, len(judged), refusals


def check_heuristic(lab: Lab) -> dict:
    def judge(shifts):
        genome = shifted(shifts)
        refused, rows = lab.judge(genome, "tuning")
        return refused, -math.inf if refused else lab.gain(genome, rows, "tuning")

    shifts, gain, evaluations, refusals = search_shifts(judge)
    names = [f"{name} {shift:+d}" for (_, name, _), shift in zip(FAMILIES, shifts, strict=True)]
    say(f"Shifts: {', '.join(names)}")
    say(f"Genome: {moves(shifted(shifts))}")
    say(f"Tuning score {gain:.4f} after {evaluations} evaluations with the baseline, {refusals} refused by a gate")
    before = values(BASELINE, lab.base("tuning"))
    after = values(shifted(shifts), lab.rows(shifted(shifts), "tuning"))
    for (_, line), left, right in zip(LINES, before, after, strict=True):
        say(f"info: {line['measure']} {left:.4g} -> {right:.4g}")
    return verdict("Headroom", 0.08 <= gain <= 0.5, f"{gain:.4f} on tuning")


def first_half(lab: Lab, rows: list[dict]) -> list[dict]:
    """The rows of the first half of the train players of each type."""
    seen, kept = {}, {}
    for player in lab.players["train"]:
        kind = player["input"]["type"]
        seen[kind] = seen.get(kind, 0) + 1
        kept[player["case"]] = seen[kind] <= lab.sizes["train"] // 2
    return [row for row in rows if kept[row["unit"]]]


def check_fit(lab: Lab) -> dict:
    found, note = lab.passing(FIT_GENOMES)
    say(f"{note}. The gates are those on the full train set.")
    tuning = [lab.gain(genome, lab.rows(genome, "tuning"), "tuning") for genome, _ in found]
    full = [lab.gain(genome, rows, "train") for genome, rows in found]
    base = values(BASELINE, first_half(lab, lab.base("train")))
    half = [score(base, values(genome, first_half(lab, rows))) for genome, rows in found]
    say("train/tuning: " + " ".join(f"{a:+.3f}/{b:+.3f}" for a, b in zip(full, tuning, strict=True)))
    size = lab.sizes["train"]
    fits = {n: statistics.correlation(side, tuning) for n, side in ((size, full), (size // 2, half))}
    for n, fit in fits.items():
        say(f"{'' if n == size else 'info: '}{n} train players per type: correlation {fit:.4f}")
    return verdict(
        "Fit", fits[size] >= 0.9, f"{fits[size]:.4f} on {size} per type, {fits[size // 2]:.4f} on {size // 2}"
    )


def lowest_type(name: str, genome: dict, rows: list[dict]) -> tuple[float, float]:
    """The lowest share over the player types, and its standard error."""
    kinds = {}
    for row in rows:
        kinds.setdefault(row["tags"]["player_type"], []).append(row)
    share, players = min((measured(name, genome, group), len(group)) for group in kinds.values())
    return share, math.sqrt(share * (1 - share) / players)


def check_gate(lab: Lab) -> dict:
    (line,) = (line for line in THRIVE["must"] if "measure" in line)
    name, limit = line["measure"], line["at_least"]
    share, error = lowest_type(name, BASELINE, lab.base("train"))
    cleared = share >= limit + 0.05 - 1e-9  # 0.9 + 0.05 is just above 0.95
    say(f"{name} at least {limit}: the baseline has {share:.4f} (standard error {error:.4f})")
    found, note = lab.passing(IMPROVED, improved=True)
    say(note)
    close = 0
    for genome, rows in found:
        value, error = lowest_type(name, genome, rows)
        near_limit = abs(value - limit) <= 2 * error
        close += near_limit
        shown = f"value {value:.4f} standard error {error:.4f} {'too close' if near_limit else 'clear'}"
        say(f"score {lab.gain(genome, rows, 'train'):+.4f} {shown}: {moves(genome)}")
    shown = f"baseline {share:.4f}, needs {limit + 0.05:.2f}; {close} of {len(found)} genomes within 2 standard errors"
    return verdict("Gate", cleared and not close, shown)


def random_genomes(lab: Lab, count: int, seed: int) -> dict | None:
    """The second comparator: the best genome that passes. `count` is the search's own number of candidates."""
    rng, refusals, best = stream("random", seed), {}, None
    for _ in range(count):
        genome = uniform(rng)
        refused, rows = lab.judge(genome, "train")
        if refused:
            refusals[refused] = refusals.get(refused, 0) + 1
            continue
        gain = lab.gain(genome, rows, "train")
        if best is None or gain > best[0]:
            best = gain, genome
    left = count
    for line in THRIVE["must"]:
        gate = line.get("check") or line["measure"]
        say(f"info: {gate} passed {left - refusals.get(gate, 0)} of {left}")
        left -= refusals.get(gate, 0)
    say(f"info: best train score {best[0]:.4f}: {moves(best[1])}" if best else "info: no genome passed the gates")
    return best and best[1]


CHECKS = {
    "time": check_time,
    "reach": check_reach,
    "bytes": check_bytes,
    "heuristic": check_heuristic,
    "noise": check_noise,
    "fit": check_fit,
    "gate": check_gate,
}


def report(lab: Lab, names: list[str]) -> bool:
    """Run the checks, then print the rows that they decide. Whether all checks ended and all rows pass."""
    rows, ended = {}, True
    print("```text")
    for name in names:
        say(f"[{name}]")
        try:
            rows |= CHECKS[name](lab)
        except OutOfDraws as stop:
            say(f"stopped: {stop}")
            ended = False
            if (row := name.title()) in IF_NOT:
                rows |= verdict(row, False, str(stop))
    print("```")
    if rows:
        print(f"\n{HEADER}\n|---|---|---|---|")
    for row, (passed, shown) in rows.items():
        print(f"| {row} | {'pass' if passed else '**fail**'} | {shown} | {'' if passed else IF_NOT[row]} |")
    return ended and all(passed for passed, _ in rows.values())


def main(argv: list[str] | None = None, sizes: dict[str, int] = SIZES) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--workers", type=int, default=1, help="processes; the numbers never depend on it")
    commands = parser.add_subparsers(dest="check", required=True)
    for name in [*CHECKS, "all", "random"]:
        command = commands.add_parser(name)
        command.add_argument("--workers", type=int, default=argparse.SUPPRESS)
        if name == "random":
            command.add_argument("--count", type=int, required=True)
            command.add_argument("--seed", type=int, required=True, help="the genomes' seed; there is no default")
            command.add_argument(
                "--out", type=Path, help="a new file for the best genome, which freeze.py compare reads"
            )
    args = parser.parse_args(argv)
    if args.workers < 1:
        parser.error("--workers must be at least 1")
    if args.check == "random" and (args.count < 1 or not 0 <= args.seed < 1 << 64):
        parser.error("--count must be at least 1 and --seed an unsigned 64-bit integer")
    # Before the hours of work. An older genome must not pass for this one.
    if args.check == "random" and args.out and (args.out.exists() or not args.out.parent.is_dir()):
        parser.error("--out must be a new file in an existing directory")
    if args.workers == 1:
        return run_check(Lab(sizes=sizes), args)
    with ProcessPoolExecutor(args.workers) as pool:
        return run_check(Lab(pool.map, sizes), args)


def run_check(lab: Lab, args: argparse.Namespace) -> int:
    if args.check == "random":
        best = random_genomes(lab, args.count, args.seed)
        if args.out and best:
            args.out.write_text(written(best), encoding="utf-8")
        return 1 if args.out and not best else 0
    return 0 if report(lab, list(CHECKS) if args.check == "all" else [args.check]) else 1


if __name__ == "__main__":
    sys.exit(main())
