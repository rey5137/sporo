"""The goals, the gate and the order check of the economy (RFC 0002 §10). A measure sums integers and divides once."""

import sporo_sim as sdk
from published import GENES, NO_CHANGE, PUBLISHED, start_values

ENOUGH = 5  # first unlocks


@sdk.summarize
def summarize(cases: list[dict]) -> list[dict]:
    rows = []
    for case in cases:
        (unit,) = case["units"]
        total = case["result"]["open"]
        times = sorted(time for time in case["result"]["unlocks"] if time is not None)
        ends = [0, *times, total]
        longest = max(b - a for a, b in zip(ends, ends[1:], strict=False))
        record = {
            "longest_wait": longest * 1000 // total,
            "unlocked": len(times),
            "missed": len(case["result"]["unlocks"]) - len(times),
        }
        rows.append({"unit": unit["id"], "record": record})
    return sorted(rows, key=lambda row: row["unit"])


def mean(rows: list[dict], field: str) -> float:
    if not rows:
        raise ValueError("expected at least one player")
    return sum(row["record"][field] for row in rows) / len(rows)


@sdk.measure("longest_wait_share")
def longest_wait_share(rows: list[dict]) -> float:
    return mean(rows, "longest_wait")


@sdk.measure("unlocks_missed")
def unlocks_missed(rows: list[dict]) -> float:
    return mean(rows, "missed")


@sdk.measure("lowest_type_share_with_5_unlocks")
def lowest_type_share(rows: list[dict]) -> float:
    if not rows:
        raise ValueError("expected at least one player")
    types = {}
    for row in rows:
        reached = types.setdefault(row["tags"]["player_type"], [0, 0])
        reached[0] += row["record"]["unlocked"] >= ENOUGH
        reached[1] += 1
    return min(reached / players for reached, players in types.values())


@sdk.measure_output("changes_from_published")
def changes_from_published(tuned: dict, baseline: dict) -> int:
    return sum(
        tier.get(gene, NO_CHANGE) != NO_CHANGE
        for table, genes in GENES.items()
        for tier in tuned.get(table, {}).values()
        for gene in genes.values()
    )


def unknown_name(tuned: dict) -> str | None:
    """The first table, tier or gene that the simulator would ignore without a word."""
    for table, tiers in sorted(tuned.items()):
        if table not in GENES:
            return f"table {table}"
        known = [str(tier) for tier in range(1, len(PUBLISHED[table]) + 1)]
        for tier, genes in sorted(tiers.items()):
            if tier not in known:
                return f"{table} tier {tier}"
            for gene in sorted(genes):
                if gene not in GENES[table].values():
                    return f"{table} tier {tier} gene {gene}"
    return None


@sdk.check("in_tier_order")
def in_tier_order(tuned: dict, baseline: dict, params: dict) -> dict:
    if name := unknown_name(tuned):
        return {"pass": False, "reason": f"unknown {name}"}
    for table in GENES:
        costs = start_values(tuned, table, "cost")
        for tier in range(1, len(PUBLISHED[table])):
            if costs[tier - 1] >= costs[tier]:
                return {"pass": False, "reason": f"{table} tier {tier + 1} costs no more than tier {tier}"}
    return {"pass": True, "reason": ""}
