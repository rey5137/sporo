"""The pilot's score, gates, bootstrap, heuristic and genomes (RFC 0002 §10, D-32, D-88). Small sets only."""

import copy
import itertools
import math
from types import SimpleNamespace

import generate
import pilot
import pytest

SMALL = {"train": 10, "tuning": 5}


def row(name, longest, missed, kind="clicker"):
    record = {"longest_wait": longest, "unlocked": 19 - missed, "missed": missed}
    return {"unit": name, "tags": {"player_type": kind}, "record": record}


def baseline_with(**steps):
    """The baseline with genes such as workers_5_cost_step set."""
    genome = copy.deepcopy(pilot.BASELINE)
    for place, step in steps.items():
        table, tier, gene = place.split("_", 2)
        genome[table][tier][gene] = step
    return genome


def test_score_is_the_engines_own_number():
    """D-32. `sporo diff` gave these numbers for one candidate of a scratch run of the CLI: examples/economy.toml with
    60 cases, population 10, mutate_pct 9 and one season, on `generate.py train --seed 1 --per-type 20`."""
    genome = baseline_with(
        research_1_price_step=11,
        research_1_reputation_step=9,
        research_3_reputation_step=11,
        research_4_price_step=9,
        research_9_price_step=11,
        research_9_reputation_step=9,
        workers_5_cost_step=11,
        workers_8_rate_step=9,
    )
    lab = pilot.Lab(sizes={"train": 20, "tuning": 1})
    refused, rows = lab.judge(genome, "train")
    assert refused is None
    assert pilot.values(pilot.BASELINE, lab.base("train")) == [508.65, 3.4, 0]
    assert pilot.values(genome, rows) == [504.85, 3.316666666666667, 8]
    assert lab.gain(genome, rows, "train") == -0.0488785714350929
    assert lab.gain(pilot.BASELINE, lab.base("train"), "train") == 0


def test_score_by_hand(monkeypatch):
    # (4 x 0.2 + 2 x -0.25 + 1 x -1) / 7
    assert pilot.score([500, 4, 0], [400, 5, 19]) == pytest.approx(-0.1)
    with pytest.raises(ValueError, match="without a scale"):
        pilot.score([0, 4, 0], [400, 5, 19])
    with pytest.raises(ValueError, match="with a scale"):
        pilot.score([500, 4, 1], [400, 5, 19])
    monkeypatch.setattr(
        pilot, "LINES", [("more", {"measure": "a", "weight": 3}), ("less", {"measure": "b", "weight": 1})]
    )
    assert pilot.score([10, 10], [15, 5]) == 0.5


def test_gates():
    assert pilot.failed_check(pilot.BASELINE) is None
    assert pilot.failed_check(baseline_with(research_11_price_step=0)) == "in_tier_order"
    rows = [row(str(i), 0, 0) for i in range(9)]
    assert pilot.failed_threshold({}, [*rows, row("x", 0, 19)]) is None
    assert pilot.failed_threshold({}, [*rows[1:], row("x", 0, 19)]) == "lowest_type_share_with_5_unlocks"


def test_bootstrap_draws_pairs_within_each_type():
    """Two clickers, of whom the second waits half as long, and two idlers that differ but do not change."""
    base = [row("a", 400, 4), row("b", 400, 4), row("c", 100, 4, "idler"), row("d", 100, 4, "idler")]
    rows = [row("a", 400, 4), row("b", 200, 4), *base[2:]]
    gains = pilot.resampled((pilot.BASELINE, base, rows, 0, 200))
    # 0, 1 or 2 draws of b save 0, 200 or 400 of the 1000 waited. Drawing across types would give other totals.
    expected = [4 * saved / 1000 / 7 for saved in (0, 200, 400)]
    counts = [sum(math.isclose(gain, value, abs_tol=1e-12) for gain in gains) for value in expected]
    assert sum(counts) == len(gains) == 200
    assert 70 <= counts[1] <= 130 and min(counts) >= 25
    assert gains == pilot.resampled((pilot.BASELINE, base, rows, 0, 200))
    assert gains != pilot.resampled((pilot.BASELINE, base, rows, 1, 200))
    with pytest.raises(ValueError, match="other players"):
        pilot.resampled((pilot.BASELINE, base, rows[::-1], 0, 1))


def judge_towards(goal, refuses=lambda shifts: False):
    """A smooth score with its peak at `goal`, and every genome that the search asked for."""
    asked = []

    def judge(shifts):
        asked.append(tuple(shifts))
        gain = 10 - sum(abs(a - b) for a, b in zip(shifts, goal, strict=True)) / 10
        return ("in_tier_order", -math.inf) if refuses(shifts) else (None, gain)

    return judge, asked


def test_heuristic_counts_every_genome_once():
    judge, asked = judge_towards((4, -6, 10, -2))
    shifts, gain, evaluations, refusals = pilot.search_shifts(judge)
    assert (shifts, gain, refusals) == ([4, -6, 10, -2], 10, 0)
    # The baseline, 4 families of 10, and 3 again: the last family's second round would repeat its first.
    assert evaluations == 71 and len(asked) == 70
    assert len(dict.fromkeys(asked)) == len(asked) and (0, 0, 0, 0) not in asked


def test_heuristic_stops_at_80():
    """The first round moves every family and the second moves them on, which would take 81."""
    asked = []

    def judge(shifts):
        asked.append(shifts)
        return None, float(len(asked))

    assert pilot.search_shifts(judge)[2] == 80 and len(asked) == 79


def test_heuristic_without_a_gain_keeps_the_baseline():
    asked = []
    found = pilot.search_shifts(lambda shifts: asked.append(shifts) or (None, 0.0))
    assert found == ([0, 0, 0, 0], 0.0, 41, 0) and len(asked) == 40


def test_heuristic_never_takes_a_refused_genome():
    judge, asked = judge_towards((4, 0, 0, 0), refuses=lambda shifts: shifts[0] > 2)
    shifts, _, evaluations, refusals = pilot.search_shifts(judge)
    assert shifts == [2, 0, 0, 0]
    assert refusals == sum(shifts[0] > 2 for shifts in asked) == 4 and evaluations == len(asked) + 1


def test_shift_is_shared_and_held_in_range():
    genome = pilot.shifted([10, -10, 3, 0])
    assert all(genes == {"cost_step": 20, "rate_step": 0} for genes in genome["workers"].values())
    assert all(genes == {"price_step": 13, "reputation_step": 10} for genes in genome["research"].values())
    assert pilot.shifted([12, 0, 0, 0])["workers"]["1"]["cost_step"] == 20
    assert pilot.shifted([0, 0, 0, 0]) == pilot.BASELINE


def steps(genome):
    return [step for table in genome.values() for genes in table.values() for step in genes.values()]


def test_drawn_genomes():
    first, second = pilot.stream("near", 1), pilot.stream("near", 1)
    drawn = [pilot.near(first) for _ in range(300)]
    assert drawn == [pilot.near(second) for _ in range(300)]
    moved = [[step - 10 for step in steps(genome) if step != 10] for genome in drawn]
    assert sorted(dict.fromkeys(map(len, moved))) == [1, 2, 3, 4, 5, 6]
    assert sorted(dict.fromkeys(itertools.chain(*moved))) == [step for step in range(-10, 11) if step]
    wild = [pilot.uniform(pilot.stream("random", seed)) for seed in (1, 1, 2)]
    assert wild[0] == wild[1] != wild[2] and len(steps(wild[0])) == 38
    rng = pilot.stream("random", 1)
    assert sorted(dict.fromkeys(step for _ in range(20) for step in steps(pilot.uniform(rng)))) == list(range(21))


def test_refused_draws_are_counted():
    """Five draws. Both refused ones and the one without a gain are reported, and only `improved` skips the last."""
    lab = pilot.Lab(sizes=SMALL)
    base, better = lab.base("train"), copy.deepcopy(lab.base("train"))
    for one in better:
        one["record"]["longest_wait"] = 0
    good, same = (baseline_with(workers_1_rate_step=n) for n in (11, 12))
    lab.drawn = [
        ({}, "in_tier_order", None),
        (same, None, base),
        (good, None, better),
        ({}, "lowest_type_share_with_5_unlocks", base),
        (good, None, better),
    ]
    found, note = lab.passing(2, improved=True)
    assert [genome for genome, _ in found] == [good, good]
    counted = "refused 2 (in_tier_order 1, lowest_type_share_with_5_unlocks 1)"
    assert note == f"5 draws, {counted}, passed without a gain 1"
    found, note = lab.passing(3)
    assert [genome for genome, _ in found] == [same, good, good] and note == f"5 draws, {counted}"


def test_running_out_of_draws_fails_the_row_and_still_prints_the_table(monkeypatch, capsys):
    monkeypatch.setattr(pilot, "MOST_DRAWS", 3)
    monkeypatch.setattr(pilot, "failed_check", lambda genome: "in_tier_order")
    lab = pilot.Lab(sizes=SMALL)
    assert pilot.report(lab, ["reach", "noise", "fit", "gate"]) is False
    out = capsys.readouterr().out
    assert "stopped: only 0 of 5 genomes in 3 draws" in out and "| Reach |" in out
    assert "| Fit | **fail** | only 0 of 30 genomes in 3 draws | enlarge train |" in out
    assert "| Gate | **fail** | only 0 of 10 genomes in 3 draws | move the gate |" in out
    # Sigma decides no row, so only the message and the exit status tell.
    assert pilot.main(["noise"], SMALL) == 1
    out = capsys.readouterr().out
    assert "stopped: only 0 of 5 genomes in 3 draws" in out and "|" not in out


@pytest.mark.parametrize(
    ("sigmas", "shown"),
    [
        ([0.8, 0.1, 0.4, 3.0, 0.2], ("sigma 0.4000, delta 0.0704", 3000)),
        ([0.5, 1.5, 9.0, 0.1, 2.0], ("sigma 1.5000, delta 0.1265", 9000)),
    ],
)
def test_sigma_delta_and_promotion_size(capsys, sigmas, shown):
    """Two gains that differ by d have a standard deviation of d / sqrt(2). Four players make sigma twice that."""
    asked = []

    def run(work, jobs):
        asked.extend((work, job[3], job[4]) for job in jobs)
        return [[0.0, sigma * math.sqrt(2) / 2] for sigma in sigmas]

    genomes = [(pilot.BASELINE, [])] * 5
    lab = SimpleNamespace(passing=lambda count: (genomes[:count], ""), base=lambda name: [None] * 4, run=run)
    lab.gain = lambda genome, rows, name: 0.0
    assert pilot.check_noise(lab) == {}
    out = capsys.readouterr().out
    assert shown[0] in out and f"the promotion set holds {shown[1]} players" in out
    assert asked == [(pilot.resampled, seed, 1000) for seed in range(5)]


def reach_lab(*groups):
    """Players as (type, how many, first unlocks)."""
    ends = [(kind, count) for kind, players, count in groups for _ in range(players)]
    lab = SimpleNamespace(players={"tuning": [{"input": {"type": kind}} for kind, _ in ends]})
    lab.results = lambda genome, name: [{"unlocks": [1] * count + [None] * (19 - count)} for _, count in ends]
    return lab


@pytest.mark.parametrize(("count", "passed"), [(7, False), (8, True), (11, True), (12, False)])
def test_reach_limits(count, passed):
    """40% to 60% of 19 is 7.6 to 11.4."""
    assert pilot.check_reach(reach_lab(("clicker", 5, count), ("idler", 5, 19)))["Reach"][0] is passed


def test_reach_names_tiers_under_a_tenth(capsys):
    assert pilot.check_reach(reach_lab(("clicker", 9, 9), ("idler", 1, 19)))["Reach"][0]
    assert "Tiers under 10%: none" in capsys.readouterr().out
    assert not pilot.check_reach(reach_lab(("clicker", 10, 9), ("idler", 1, 19)))["Reach"][0]
    assert "Tiers under 10%: research 10, research 11, workers 1," in capsys.readouterr().out


@pytest.mark.parametrize(("gain", "passed"), [(0.0799, False), (0.08, True), (0.5, True), (0.5001, False)])
def test_headroom_limits(monkeypatch, gain, passed):
    monkeypatch.setattr(pilot, "search_shifts", lambda judge: ([1, 0, 0, 0], gain, 41, 0))
    rows = [row("a", 400, 4)]
    lab = SimpleNamespace(base=lambda name: rows, rows=lambda genome, name: rows)
    assert pilot.check_heuristic(lab)["Headroom"][0] is passed


@pytest.mark.parametrize(("full", "half", "passed"), [(0.901, 0.5, True), (0.899, 1.0, False)])
def test_fit_limit_is_on_the_full_train_set(monkeypatch, full, half, passed):
    def correlated(r):
        """Values whose correlation with 1, -1, 1, -1 is r."""
        return [r * a + math.sqrt(1 - r * r) * b for a, b in ((1, 1), (-1, 1), (1, -1), (-1, -1))]

    sides = {"tuning": [1, -1, 1, -1], "train": correlated(full)}
    lab = SimpleNamespace(sizes={"train": 1000}, passing=lambda count: ([(i, None) for i in range(4)], ""))
    lab.gain = lambda genome, rows, name: sides[name][genome]
    lab.rows = lab.base = lambda *asked: None
    monkeypatch.setattr(pilot, "first_half", lambda lab, rows: None)
    monkeypatch.setattr(pilot, "values", lambda genome, rows: genome)
    monkeypatch.setattr(pilot, "score", lambda base, genome: correlated(half)[genome])
    assert pilot.check_fit(lab)["Fit"] == (passed, f"{full:.4f} on 1000 per type, {half:.4f} on 500")


@pytest.mark.parametrize(
    ("baseline", "improved", "passed"),
    [(950, 918, True), (949, 918, False), (950, 917, False), (1000, 1000, True)],
)
def test_gate_limits(baseline, improved, passed):
    """Of 1000 players. Two standard errors are 0.01735 at 0.918 and 0.01745 at 0.917, from the gate's 0.9."""

    def reached(count):
        return [row(str(i), 0, 0 if i < count else 19) for i in range(1000)]

    genomes = [(pilot.BASELINE, reached(count)) for count in [1000] * 9 + [improved]]
    lab = SimpleNamespace(base=lambda name: reached(baseline), gain=lambda *asked: 0.1)
    lab.passing = lambda count, improved: (genomes[:count], "")
    assert pilot.check_gate(lab)["Gate"][0] is passed


def test_random_reports_each_gate_and_the_best(capsys):
    order, threshold = "in_tier_order", "lowest_type_share_with_5_unlocks"
    draws = [(order, 0), (None, 0.1), (threshold, 0), (None, 0.3), (order, 0), (None, 0.2)]
    judged = []

    def judge(genome, name):
        judged.append(genome)
        return draws[len(judged) - 1][0], len(judged) - 1

    lab = SimpleNamespace(judge=judge, gain=lambda genome, position, name: draws[position][1])
    pilot.random_genomes(lab, 6, 7)
    rng = pilot.stream("random", 7)
    assert judged == [pilot.uniform(rng) for _ in range(6)]
    gates = [f"info: {order} passed 4 of 6", f"info: {threshold} passed 3 of 4"]
    out = capsys.readouterr().out
    assert out.splitlines()[:2] == gates
    best = f"info: best train score 0.3000: {pilot.moves(judged[3])}"
    assert " ".join(out.split()) == " ".join([*gates, best])

    judged.clear()
    draws[:] = [(order, 0), (threshold, 0)]
    pilot.random_genomes(lab, 2, 7)
    lines = [f"info: {order} passed 1 of 2", f"info: {threshold} passed 0 of 1", "info: no genome passed the gates"]
    assert capsys.readouterr().out.splitlines() == lines


def test_random_writes_its_best_genome(monkeypatch, tmp_path, capsys):
    """`read` gives the same genome back. A uniform draw seldom passes the order check, so these draws stay near."""
    monkeypatch.setattr(pilot, "uniform", pilot.near)
    best, find = [], pilot.random_genomes
    monkeypatch.setattr(pilot, "random_genomes", lambda *given: best.append(find(*given)) or best[-1])
    texts = []
    for name in ("a", "b"):
        assert pilot.main(["random", "--count", "4", "--seed", "1", "--out", str(tmp_path / name)], SMALL) == 0
        texts.append((tmp_path / name).read_text())
    assert texts[0] == texts[1] and len(texts[0].splitlines()) == 38
    assert pilot.read(texts[0]) == best[0] != pilot.BASELINE

    for out in (tmp_path / "a", tmp_path / "none/c"):
        with pytest.raises(SystemExit) as stopped:
            pilot.main(["random", "--count", "4", "--seed", "1", "--out", str(out)], SMALL)
        assert stopped.value.code == 2 and "--out must be a new file" in capsys.readouterr().err

    monkeypatch.setattr(pilot, "failed_check", lambda genome: "in_tier_order")
    assert pilot.main(["random", "--count", "4", "--seed", "1", "--out", str(tmp_path / "c")], SMALL) == 1
    assert not (tmp_path / "c").exists()


WHY = """candidate 4f64
run 5010
season 3
niche clicker
child 1
kind bred
parents 4812 6ff0
gate pass
rule research.1.price_step baseline 10 value 7 from 4f64 season 3 mutated
rule workers.8.cost_step baseline 10 value 20 from 4812 season 1 mutated (line cut there)
36 other rules keep the baseline value
"""


def test_genome_from_paths_or_from_why():
    expected = baseline_with(research_1_price_step=7, workers_8_cost_step=20)
    assert pilot.read(WHY) == expected
    assert pilot.read("research.1.price_step = 7\nworkers.8.cost_step = 20\n") == expected
    assert pilot.read('"research.1.price_step" = 7\n[workers.8]\ncost_step = 20\n') == expected


@pytest.mark.parametrize(
    "text, reason",
    [
        ("", "no gene"),
        ("[workers.1]", "no gene"),
        ("workers.1.cost_step = 1\nworkers.1.cost_step = 2", "overwrite"),
        ('"workers.1.cost_step" = 1\nworkers.1.cost_step = 2', "twice"),
        ("workers.9.cost_step = 1", "workers.9.cost_step is not a gene"),
        ("workers.1 = 1", "workers.1 is not a gene"),
        ("workers.1.price_step = 1", "workers.1.price_step is not a gene"),
        ("workers.1.cost_step = 21", "from 0 to 20"),
        ("workers.1.cost_step = -1", "from 0 to 20"),
        ("workers.1.cost_step = true", "must be an integer"),
        (WHY.replace("36 other rules keep the baseline value\n", ""), "not the whole output"),
        (WHY.replace("36 other", "35 other"), "not the genes"),
        (WHY.replace("price_step baseline 10", "price_step baseline 9"), "another setup"),
    ],
)
def test_genome_file_is_refused(text, reason):
    with pytest.raises(ValueError, match=reason):
        pilot.read(text)


def test_gate_takes_the_lowest_type_and_its_error():
    rows = [row(str(i), 0, 0 if i < 9 else 19) for i in range(10)] + [row("x", 0, 0, "idler")]
    share, error = pilot.lowest_type("lowest_type_share_with_5_unlocks", {}, rows)
    assert share == 0.9 and error == pytest.approx(math.sqrt(0.9 * 0.1 / 10))


@pytest.mark.parametrize(("seconds", "passed"), [(9, True), (11, False)])
def test_time_row_fails_past_ten_seconds(monkeypatch, capsys, seconds, passed):
    clock = itertools.count(0, seconds)
    monkeypatch.setattr(pilot.time, "process_time", lambda: next(clock))
    lab = pilot.Lab(sizes=SMALL)
    monkeypatch.setattr(pilot, "play", lambda job: [])
    lab.players["train"] = [None] * 3000
    assert pilot.report(lab, ["time"]) is passed
    # 100 seasons of 60 candidates on 3000 players.
    assert f"1000 train players per type: {6000 * seconds / 3600:.1f} CPU hours" in capsys.readouterr().out


def test_failed_row_sets_the_exit_status(monkeypatch, capsys):
    for passed, status in ((True, 0), (False, 1)):
        monkeypatch.setitem(pilot.CHECKS, "fit", lambda lab, passed=passed: pilot.verdict("Fit", passed, "0.5"))
        assert pilot.main(["fit"], SMALL) == status
        assert ("| Fit | **fail** | 0.5 | enlarge train |" in capsys.readouterr().out) is not passed


def test_results_of_300_tuning_players_are_pinned():
    """The "Bytes" row: CI computes this on Linux and macOS."""
    lab = pilot.Lab(sizes={"train": 1, "tuning": pilot.SIZES["tuning"]})
    assert pilot.digest(lab) == "eb987c1743cd10d1686e6eb72f3360c8cf6cf102b53dabb4705995e532d0068a"


def test_same_output_for_1_and_3_workers(monkeypatch, capsys):
    """INV-1 and INV-2: each command twice, on train and tuning players only."""
    for name, value in {"RESAMPLES": 30, "MOST_EVALUATIONS": 14, "FIT_GENOMES": 6, "IMPROVED": 2}.items():
        monkeypatch.setattr(pilot, name, value)
    asked, draw = [], generate.players
    monkeypatch.setattr(generate, "players", lambda name, *rest: asked.append(name) or draw(name, *rest))
    commands = [[name] for name in pilot.CHECKS if name != "time"] + [["random", "--count", "12", "--seed", "1"]]
    for command in commands:
        shown = []
        for workers in ("1", "3"):
            status = pilot.main([*command, "--workers", workers], SMALL)
            shown.append((status, capsys.readouterr().out))
        assert shown[0] == shown[1] and len(shown[0][1]) > 60, command
    assert sorted(dict.fromkeys(asked)) == ["train", "tuning"]
    with pytest.raises(ValueError, match="train and tuning players only"):
        pilot.Lab(sizes={"train": 1, "promotion": 1})


@pytest.mark.parametrize(
    "arguments",
    [
        [],
        ["fit", "--workers", "0"],
        ["random", "--count", "5"],
        ["random", "--count", "0", "--seed", "1"],
        ["random", "--count", "5", "--seed", "-1"],
    ],
)
def test_command_refuses(arguments):
    with pytest.raises(SystemExit) as stopped:
        pilot.main(arguments, SMALL)
    assert stopped.value.code == 2
