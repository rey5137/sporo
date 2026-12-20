"""Promotion statistics and the equal-strength calibration (R-M0-07, AC-M0-11, AC-M0-20)."""

from concurrent.futures import ProcessPoolExecutor
from dataclasses import replace
from pathlib import Path

import pytest
from generate_null import RECORDS, generate_row

from sporo0 import judge
from sporo0.config import load_setup
from sporo0.inputs import STYLES, Deck, Inputs
from sporo0.judge import Record

SETUP = Path(__file__).resolve().parents[1] / "examples/cardgame.toml"


def _inputs(seed, size):
    decks = tuple(Deck(i, style, ()) for j, style in enumerate(STYLES) for i in range(j * size, (j + 1) * size))
    return Inputs("promotion", seed, decks, ())


def _result(inputs, wins, matches, changes=0):
    records = tuple(Record(d.id, w, matches) for d, w in zip(inputs.decks, wins, strict=True))
    return judge._aggregate(inputs, records, changes)


def _twice(*args, **kwargs):
    first = judge.bootstrap(*args, **kwargs)
    assert first == judge.bootstrap(*args, **kwargs)
    return first


@pytest.mark.parametrize("wins, verdict", [(510, "pass"), (590, "fail"), (589, "fail")])
def test_promotion_gain(wins, verdict):
    """AC-M0-11: known improvement, baseline itself and a small positive gain."""
    inputs = _inputs(2, 2)
    thrive = load_setup(SETUP).thrive
    baseline = _result(inputs, [590, 410] * 3, 1000)
    candidate = _result(inputs, [wins, 1000 - wins] * 3, 1000, int(wins != 590))
    result = _twice(inputs, thrive, baseline, candidate, 42)
    assert result.verdict == verdict
    if wins == 589:
        assert 0 < result.lower < 0.05
    if wins == 590:
        assert result.lower == result.whole == 0.0


def test_promotion_threshold():
    """AC-M0-11: exactly 500 lower scores are allowed and equality at the threshold fails."""
    assert (judge.RESAMPLES, judge.TEST_INDEX, judge.MIN_GAIN) == (10000, 500, 0.05)
    for count, expected in ((500, "pass"), (501, "fail")):
        scores = [0.06] * (10000 - count) + [0.05] * count
        assert judge._verdict(scores, 0.07, judge.MIN_GAIN).verdict == expected


def test_null_records_replay():
    """AC-M0-20: reproduce both sets of published-card matches for input seed 2."""
    expected = RECORDS.read_bytes().splitlines(keepends=True)[0]
    assert generate_row(2) == generate_row(2) == expected


def _trial(row):
    seed, matches, *wins = map(int, row.split())
    assert matches == 34 and len(wins) == 36
    assert sum(wins[:18]) == sum(wins[18:]) == 306
    inputs = _inputs(seed, 6)
    baseline = _result(inputs, wins[:18], matches)
    candidate = _result(inputs, wins[18:], matches)
    thrive = load_setup(SETUP).thrive
    result = _twice(inputs, thrive, baseline, candidate, 42, minimum=0.0)
    if seed == 19:
        default = _twice(inputs, thrive, baseline, candidate, 42)
        assert 0 < result.lower == default.lower <= 0.05
        assert result.verdict == "pass" and default.verdict == "fail"
        identical = _twice(inputs, thrive, baseline, baseline, 42, minimum=0.0)
        assert identical.lower == 0.0 and identical.verdict == "fail"
    return seed, result.verdict


def test_promotion_false_positives(capsys):
    """AC-M0-20: at a nominal 5% rate, P(Binomial(200, .05) > 18) is about 0.58% (R-QA-04)."""
    with ProcessPoolExecutor(max_workers=4) as pool:
        results = list(pool.map(_trial, RECORDS.read_bytes().splitlines()))
    assert [seed for seed, _ in results] == list(range(2, 202))
    passes = [seed for seed, verdict in results if verdict == "pass"]
    with capsys.disabled():
        print(
            f"AC-M0-20: {len(passes)}/200 passes {passes}, project 42, input seeds 2-201, "
            "18 decks (6/style), 306 matches/side, 10000 draws, minimum 0"
        )
    assert len(passes) <= 18


def test_promotion_draws(monkeypatch):
    """R-M0-07: asymmetric styles, paired id order, stream continuity, drawn denominator and fixed changes."""
    decks = tuple(Deck(i, style, ()) for i, style in enumerate(("fast", "slow", "fast", "combo", "combo", "fast")))
    inputs = Inputs("promotion", 2, decks[::-1], ())
    thrive = load_setup(SETUP).thrive
    baseline = _result(inputs, [55, 53, 61, 57, 54, 58], 100)
    candidate = _result(inputs, [52, 55, 59, 51, 53, 54], 100, 7)

    def expected(ids):
        before, after = [
            judge._aggregate(
                inputs,
                tuple(sorted((r for r in side.records for _ in range(ids.count(r.id))), key=lambda r: r.id)),
                changes,
            )
            for side, changes in ((baseline, 0), (candidate, 7))
        ]
        return judge.score(thrive, after, before).value

    first = expected([4, 3, 5, 2, 5, 1])
    third = expected([3, 3, 0, 5, 0, 1])
    verdict = judge._verdict

    def inspect(scores, whole, minimum):
        assert len(scores) == 10000
        assert scores[:3] == [first, first, third]
        assert whole == expected(list(range(6)))
        return verdict(scores, whole, minimum)

    monkeypatch.setattr(judge, "_verdict", inspect)
    assert _twice(inputs, thrive, baseline, candidate, 42).lower is not None


@pytest.mark.parametrize("before,after", [([50, 60], [60, 60]), ([40, 60], [60, 60]), ([60, 60], [40, 60])])
def test_promotion_undefined_draw(before, after):
    """R-M0-17: zero baseline distance or no pick weight on either side stops the test."""
    inputs = _inputs(2, 2)
    thrive = load_setup(SETUP).thrive
    baseline = _result(inputs, before * 3, 100)
    candidate = _result(inputs, after * 3, 100)
    whole = judge.score(thrive, candidate, baseline).value
    assert _twice(inputs, thrive, baseline, candidate, 42) == judge.PromotionResult("undefined", None, whole)


def test_promotion_nan_draws_cannot_pass():
    """R-M0-17: NaNs from opposing overflows can leave a passing score at the tested index after sorting."""
    inputs = _inputs(2, 20)
    thrive = load_setup(SETUP).thrive
    thrive = replace(
        thrive,
        less=(replace(thrive.less[0], weight=9 * 10**307),),
        more=(replace(thrive.more[0], weight=8 * 10**307),),
    )
    baseline = _result(inputs, [310, 44] * 4 + [170, 184] * 26, 354)
    candidate = _result(inputs, [240, 114] * 30, 354)
    whole = judge.score(thrive, candidate, baseline).value
    assert -float("inf") < whole < float("inf")
    assert _twice(inputs, thrive, baseline, candidate, 42) == judge.PromotionResult("undefined", None, whole)


@pytest.mark.parametrize("bad", [float("nan"), float("inf"), -float("inf")])
def test_promotion_one_nonfinite_draw(bad):
    """R-M0-17: even a single nonfinite draw outside the tested index consumes the attempt."""
    scores = [0.1] * (judge.RESAMPLES - 1) + [bad]
    assert judge._verdict(scores, 0.1, judge.MIN_GAIN) == judge.PromotionResult("undefined", None, 0.1)
