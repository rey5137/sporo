"""Protocol fixtures. The harness supplies the SDK path explicitly under python -I."""

import json
import os
import sys
import time
from pathlib import Path

root = Path(__file__).parent
mode = sys.argv[1]
sys.path[:0] = [str(root), sys.argv[2]]

import sporo_sim as sdk

# Python locale coercion and macOS CoreFoundation can add these after exec.
assert not (set(os.environ) - {"LC_CTYPE", "__CF_USER_TEXT_ENCODING"}), sorted(os.environ)
assert not list(Path.cwd().iterdir())
Path("owner-scratch").touch()
with (root / "starts").open("a") as stream:
    print(Path.cwd(), file=stream)


if mode == "early":
    import runpy

    dependency = runpy.run_path(str(root / "hidden.py"))


def broken():
    for line in sys.stdin.buffer:
        msg = json.loads(line)
        op = msg["op"]
        reply = {}
        seq = msg["seq"]
        if op == "hello":
            reply = {
                "protocol": 9 if mode == "version" else 1,
                "language": "python",
                "language_version": "test",
                "sdk": "test",
                "sdk_version": "1",
                "platform": "test",
                "measures": ["distance_from_50pct_win_rate", "changes_from_current_cards", "decks_played"],
                "checks": [] if mode == "names" else ["cards_changed_at_most"],
            }
            if mode == "empty-hello":
                reply = {}
            if mode == "array-hello":
                reply = [9, "python", "v", "sdk", "1", "linux", [], []]
        if op == "check":
            reply = {"pass": True}
        if op == "simulate":
            if mode in {"empty-case", "foreign-case"} and any(row["input"]["player"] == 1 for row in msg["cases"]):
                case = "" if mode == "empty-case" else "f" * 64
                error = {"code": "owner_exception", "case": case, "message": "failed"}
                print(json.dumps({"seq": seq, "error": error}), flush=True)
                continue
            if mode == "second-error":
                error = {"code": "owner_exception", "case": msg["cases"][-1]["case"], "message": "explicit case"}
                print(json.dumps({"seq": seq, "error": error}), flush=True)
                continue
            if mode == "second-crash" and any(row["input"]["player"] == 1 for row in msg["cases"]):
                sys.exit(3)
            if mode == "error" and len(msg["cases"]) > 1:
                error = {"code": "owner_exception", "case": msg["cases"][0]["case"], "message": "timeout or EOF"}
                print(json.dumps({"seq": seq, "error": error}), flush=True)
                continue
            if mode == "json":
                print("{", flush=True)
                continue
            if mode == "stdout":
                print("hello!", flush=True)
            if mode == "seq":
                seq += 1
            if mode == "crash":
                sys.exit(3)
            result = {"unsafe": 2**53, "nan": float("nan")}.get(mode, 17.0)
            reply = {"results": [result for _ in msg["cases"]] if mode != "count" else []}
            if mode == "array":
                reply = []
        print(json.dumps({"seq": seq, "ok": reply}), flush=True)


if mode in {
    "array",
    "empty-hello",
    "array-hello",
    "empty-case",
    "foreign-case",
    "second-crash",
    "second-error",
    "error",
    "version",
    "names",
    "json",
    "stdout",
    "seq",
    "crash",
    "unsafe",
    "nan",
    "count",
}:
    broken()
    sys.exit()


if mode == "detached":
    import subprocess

    # Spawn before the case deadline starts. Hold both pipes until scratch cleanup.
    script = """
import os, sys, time
from pathlib import Path
root, scratch, wrapper = sys.argv[1:]
for _ in range(500):
    if os.getppid() != int(wrapper):
        break
    time.sleep(0.01)
for _ in range(150):
    if not Path(scratch).exists():
        break
    time.sleep(0.01)
else:
    (Path(root) / "blocked").touch()
(Path(root) / (Path(scratch).name + ".done")).touch()
"""
    helper = subprocess.Popen(
        [sys.executable, "-I", "-S", "-c", script, str(root), str(Path.cwd()), str(os.getpid())],
        cwd=root,
        start_new_session=True,
    )


if mode == "global":
    import random

    generator = random.Random(7)

seen = 0
cache = {}

if mode == "chunk-cache":
    from sporo_sim.protocol import _Session

    original_call = _Session.call

    def cached_call(self, msg):
        if msg["op"] == "measure":
            values = [cache.setdefault(tuple(s), i) for i, s in enumerate(msg["selections"])]
            return {"values": values}
        return original_call(self, msg)

    _Session.call = cached_call


@sdk.simulate
def play(tuned, data, seed):
    global seen
    if mode == "unlisted" and data["player"] == 2:
        import hidden  # noqa: F401
    if mode == "exception":
        raise ValueError("owner fault")
    print("owner output")
    if mode == "echo":
        return {"seed": sdk.encode_seed(seed), "data": data}
    assert set(data) == {"player"}
    assert "creatures" in tuned
    if mode == "clock":
        return {**data, "value": str(time.time_ns())}
    if mode == "global":
        return {**data, "value": generator.getrandbits(32)}
    if mode == "insertion":
        return {**data, "value": cache.setdefault(data["player"], len(cache))}
    if mode == "wrapper":
        import subprocess

        # A surviving helper must leave its marker before the four attempts finish.
        script = "import pathlib,sys,time; time.sleep(6); pathlib.Path(sys.argv[1]).touch()"
        subprocess.run([sys.executable, "-I", "-c", script, str(root / "leaked")], check=True, timeout=12)
    if mode == "detached":
        time.sleep(10)
    # Batch, then the first isolated case, then only the second case time out.
    if mode == "mixed" and (len((root / "starts").read_text().splitlines()) <= 2 or data["player"] == 1):
        time.sleep(10)
    if mode == "cache":
        seen += 1
        return {**data, "value": seen}
    if mode in {"hang", "transient"} and data["player"] == 2:
        marker = root / "tried"
        if mode == "hang" or not marker.exists():
            marker.touch()
            time.sleep(10)
    return {"seed": sdk.encode_seed(seed), "player": data["player"], "luck": sdk.Rng(seed).word()}


@sdk.summarize
def records(cases):
    result = {}
    for row in cases:
        assert set(row) == {"case", "input", "result", "units"}
        if mode == "project":
            assert row["input"] == {"player": row["result"]["player"]}
        if mode == "empty-input":
            assert row["input"] == {}
        for unit in row["units"]:
            result[unit["id"]] = row["result"]
    if mode == "duplicate":
        return [{"unit": "unit-1", "record": {}}] * len(result)
    if mode == "records":
        return []
    return [{"unit": key, "record": value} for key, value in sorted(result.items(), reverse=True)]


@sdk.measure("distance_from_50pct_win_rate")
def distance(rows):
    if mode == "chunk":
        global seen
        seen += 1
        return seen
    if mode == "measure":
        return os.getpid()
    return sum(row["record"]["player"] for row in rows)


@sdk.measure("decks_played")
def decks(rows):
    assert all("play_style" in row["tags"] for row in rows)
    return float("nan") if mode == "nonfinite" else len(rows)


@sdk.measure_output("changes_from_current_cards")
def changes(tuned, baseline):
    assert tuned == baseline
    return float("-inf") if mode == "nonfinite" else 0


@sdk.check("cards_changed_at_most")
def changed(tuned, baseline, params):
    assert params == {"value": 40}
    return {"pass": mode != "bad-gate" and tuned == baseline, "reason": str(os.getpid()) if mode == "check" else ""}


sdk.run(root / "bot_matches.sim.toml")
if mode == "late":
    print("diagnostic", file=sys.__stdout__, flush=True)
