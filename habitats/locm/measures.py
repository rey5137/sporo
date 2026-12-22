"""Per-deck LOCM measures (R-M0-06)."""

import sporo_sim as sdk


@sdk.summarize
def summarize(cases):
    records = {}
    for case in cases:
        for seat, unit in enumerate(case["input"]["ids"]):
            row = records.setdefault(unit, {"matches": 0, "wins": 0, "id": case["input"]["numbers"][seat]})
            row["matches"] += 1
            row["wins"] += int(case["result"]["winner"] == seat)
    return [{"unit": key, "record": records[key]} for key in sorted(records)]


def rates(rows):
    if not rows:
        raise ValueError("expected at least one deck")
    for row in sorted(rows, key=lambda r: r["record"]["id"]):
        record = row["record"]
        yield record["wins"] / record["matches"]


@sdk.measure("distance_from_50pct_win_rate")
def distance(rows):
    total = 0.0
    for rate in rates(rows):
        total += abs(rate - 0.5)
    return total / len(rows)


@sdk.measure("decks_played")
def played(rows):
    total = squares = 0.0
    for rate in rates(rows):
        x = max(0.0, rate - 0.40)
        weight = x * x
        total += weight
        squares += weight * weight
    if not total:
        return float("nan")
    return total * total / squares


def differences(tuned, baseline):
    for key in sorted(baseline["creatures"]):
        a, b = tuned["creatures"][key], baseline["creatures"][key]
        yield sum(abs(a[k] - b[k]) for k in ("cost", "attack", "defense"))


@sdk.measure_output("changes_from_current_cards")
def changes(tuned, baseline):
    return sum(differences(tuned, baseline))


@sdk.check("cards_changed_at_most")
def changed(tuned, baseline, params):
    ok = sum(bool(n) for n in differences(tuned, baseline)) <= params["value"]
    return {"pass": ok, "reason": "" if ok else "too many changed cards"}
