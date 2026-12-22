"""A tiny raw-protocol simulator. The gap to 9 attack shrinks as a card improves, or never in flat mode.

Words in the project's `control` file change its behaviour without changing its identity.
"""

import json
import os
import signal
import sys
import time
from pathlib import Path

root, mode = Path(sys.argv[1]).parent, sys.argv[2]
control = set((root / "control").read_text().split()) if (root / "control").exists() else set()
if "dead" in control:
    sys.exit(3)
trace = None
if "record" in control:
    trace = (root / "record" / f"{os.getpid()}").open("wb")
    # Python locale coercion and macOS CoreFoundation can add these after exec.
    env = sorted(set(os.environ) - {"LC_CTYPE", "__CF_USER_TEXT_ENCODING"})
    header = {"argv": sys.argv, "cwd": os.getcwd(), "env": env, "empty": not os.listdir()}
    trace.write(json.dumps(header).encode() + b"\n")


def simulate(tuned, row):
    if "kill" in control:
        os.kill(os.getppid(), signal.SIGKILL)
        time.sleep(5)
    if "hang" in control:
        time.sleep(5)
    if "raise" in control:
        raise ValueError(f"bad input {row['input']}")
    if "stderr" in control:
        print(row["input"], file=sys.stderr, flush=True)
    gap = 5 if mode == "flat" else abs(9 - tuned["creatures"]["1"]["attack"])
    if "shift" in control:
        gap += 0.5
    return {"gap": gap + int(row["seed"]) % 7 / 100, "broken": row["input"].get("broken", False)}


def main():
    tuned, tables = None, {}
    for line in sys.stdin.buffer:
        if trace:
            trace.write(line)
            trace.flush()
        msg = json.loads(line)
        op = msg["op"]
        ok = {}
        if op == "hello":
            ok = {"protocol": 1, "language": "python", "language_version": "test", "sdk": "raw", "sdk_version": "1"}
            ok |= {"platform": "test", "measures": ["gap"], "checks": ["open"]}
        if op == "load":
            tuned = msg["tuned"]
        if op == "simulate":
            try:
                ok = {"results": [simulate(tuned, row) for row in msg["cases"]]}
            except ValueError as err:
                error = {"code": "owner_exception", "message": str(err)}
                print(json.dumps({"seq": msg["seq"], "error": error}), flush=True)
                continue
        if op == "summarize":
            assert all(set(row["input"]) == {"x"} for row in msg["cases"])
            units = [(unit["id"], row["result"]) for row in msg["cases"] for unit in row["units"]]
            ok = {"records": [{"unit": unit, "record": result} for unit, result in units]}
        if op == "table":
            tables[msg["table"]] = [row["record"] for row in msg["rows"]]
        if op == "forget":
            del tables[msg["table"]]
        if op == "measure":
            rows = tables[msg["table"]]
            broken = any(row["broken"] for row in rows)
            means = [sum(rows[i]["gap"] for i in chosen) / len(chosen) for chosen in msg["selections"]]
            ok = {"values": ["nan" if broken else mean for mean in means]}
        if op == "check":
            ok = {"pass": True}
        print(json.dumps({"seq": msg["seq"], "ok": ok}), flush=True)


main()
