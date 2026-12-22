"""Compare the elites, scores and organ states of two finished search stores, byte for byte (AC-M1-24).

compare_stores.py STORE STORE        STORE is a `.sporo` directory. Exits 1 with one line for each difference.
compare_stores.py --dump STORE       print the compared rows of one store, sorted, one JSON object a line.

Stores are opened read-only and `vault/` is never opened. A store that holds promotion rows is refused, except
by `--dump --allow-promotion-rows`, which the golden test uses on its own made-up rows.

Fields that carry a clock value are never selected: facts.expires_at, inputs.day, jobs.lease_until, events.time
and orphans.first_seen.
"""

import hashlib
import json
import sqlite3
import sys
from pathlib import Path

CLOSED = 7

SEASONS = """SELECT s.run_id AS run, s.season_no AS season, s.seed, s.plan_hash, s.inputset_hash,
    s.senses_hash, s.organ_state_hash AS before, a.state_hash AS after, p.stage
    FROM seasons s JOIN season_progress p ON p.fact = s.fact
    LEFT JOIN season_states a ON a.season_id = s.season_id"""
ELITES = """SELECT s.run_id AS run, s.season_no AS season, e.niche, e.rank, e.cand_id, e.elite_id, f.status,
    f.blob_hash AS blob
    FROM elites e JOIN facts f ON f.id = e.fact JOIN seasons s ON s.season_id = e.season"""
SCORES = """SELECT c.score_key, c.run_set_hash, c.judge_version, c.score_plan_hash, c.gates, c.vector, f.status,
    f.blob_hash AS blob
    FROM scores c JOIN facts f ON f.id = c.fact"""
PLANS = "SELECT p.plan_hash, f.blob_hash FROM plans p JOIN facts f ON f.id = p.fact"


class Refused(Exception):
    pass


def blob(store, digest):
    data = (store / "blobs" / digest).read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise Refused(f"{store}: blob {digest} does not match its hash")
    return data


def read(store, promotion_rows=False):
    """The compared rows as sorted lines by kind, the best score of each season and whether every run finished."""
    path = store / "store.sqlite"
    if not path.is_file():
        raise Refused(f"{store}: no store.sqlite")
    db = sqlite3.connect(f"{path.resolve().as_uri()}?mode=ro", uri=True)
    db.row_factory = sqlite3.Row
    try:
        held = db.execute("SELECT count(*) FROM input_cases WHERE split = 'promotion'").fetchone()[0]
        if held and not promotion_rows:
            raise Refused(f"{store}: holds promotion rows, refused")
        seasons = [dict(row) for row in db.execute(SEASONS)]
        elites = [dict(row) for row in db.execute(ELITES)]
        scores = [dict(row) for row in db.execute(SCORES)]
        plans = dict(db.execute(PLANS).fetchall())
    finally:
        db.close()
    best, closed, wanted = {}, {}, {}
    for row in seasons:
        run, stage = row["run"], row.pop("stage")
        wanted[run] = int(json.loads(blob(store, plans[row["plan_hash"]]))["run"]["seasons"])
        closed[run] = closed.get(run, 0) + (stage == CLOSED)
        blob(store, row["before"])
        if row["after"] is not None:
            archives = json.loads(blob(store, row["after"]))["archives"]
            scored = [float(elite["overall"]) for cells in archives.values() for elite in cells.values()]
            if scored:
                best[run, row["season"]] = max(scored)
    for row in elites + scores:
        blob(store, row["blob"])
    rows = {"seasons and organ states": seasons, "elites": elites, "scores": scores}
    lines = {
        kind: sorted(json.dumps(row, sort_keys=True, separators=(",", ":")) for row in found)
        for kind, found in rows.items()
    }
    finished = bool(wanted) and all(closed[run] == count for run, count in wanted.items())
    return lines, best, finished


def compare(left, right):
    try:
        read_both = [read(left), read(right)]
    except (Refused, OSError, sqlite3.Error, KeyError, ValueError) as error:
        print(f"cannot compare: {error}")
        return 1
    failures = [f"unfinished: {store}" for store, (_, _, done) in zip((left, right), read_both) if not done]
    (first, best, _), (second, _, _) = read_both
    for kind in first:
        if first[kind] != second[kind]:
            only = len(set(first[kind]) - set(second[kind])), len(set(second[kind]) - set(first[kind]))
            failures.append(f"differ: {kind} ({only[0]} rows only in {left}, {only[1]} only in {right})")
    for (run, season), score in sorted(best.items()):
        print(f"season {season} best score {score} (run {run[:12]})")
    for failure in failures:
        print(failure)
    if not failures:
        print(f"same: {len(first['elites'])} elites, {len(first['scores'])} scores")
    return 1 if failures else 0


def dump(store, promotion_rows):
    lines, _, finished = read(store, promotion_rows)
    if not finished:
        raise Refused(f"unfinished: {store}")
    for kind, found in lines.items():
        for line in found:
            print(f'{{"kind":"{kind}","row":{line}}}')


if __name__ == "__main__":
    args = sys.argv[1:]
    if args[:1] == ["--dump"]:
        allow = args[1:2] == ["--allow-promotion-rows"]
        dump(Path(args[-1]), allow)
    elif len(args) == 2:
        sys.exit(compare(Path(args[0]), Path(args[1])))
    else:
        sys.exit("usage: compare_stores.py STORE STORE | --dump STORE")
