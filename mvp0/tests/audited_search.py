"""Audit the full search and its spawned simulation workers (AC-M0-16)."""

import json
import os
import sys
from pathlib import Path

train = Path("data/train").resolve()
promotion = Path("data/promotion").resolve()
opened = set()


def audit(event: str, args: tuple) -> None:
    if event == "open" and isinstance(args[0], (str, bytes)):
        path = Path(os.fsdecode(args[0])).resolve()
        if path.is_relative_to(promotion):
            print(f"promotion access: {path}", file=sys.stderr, flush=True)
        if path.parent == train:
            opened.add(path.name)
    elif event == "import" and args[0] == "sporo0.promotion":
        print(f"promotion access: {args[0]}", file=sys.stderr, flush=True)


# Spawn runs this file again as __mp_main__ before importing the simulation tasks.
sys.addaudithook(audit)
if __name__ == "__main__" and sys.argv[1] == "--probe-worker":
    from concurrent.futures import ProcessPoolExecutor
    from multiprocessing import get_context

    with ProcessPoolExecutor(max_workers=1, mp_context=get_context("spawn")) as pool:
        print(pool.submit(Path.read_bytes, promotion / "decks.toml").result().decode())
elif __name__ == "__main__":
    from sporo0.search import run_search, save_archive

    result = run_search(Path(sys.argv[1]), int(sys.argv[2]), 2, 3)
    print(result.proposal.evaluation.digest.hex())
    print(save_archive(result))
    if "sporo0.promotion" in sys.modules:
        print("promotion access: sporo0.promotion", file=sys.stderr, flush=True)
    print(json.dumps(sorted(opened)))
