"""Economy protocol adapter (R-M1-06, RFC 0002 §10)."""

import sys
from pathlib import Path

here = Path(__file__).resolve().parent
sys.path[:0] = [str(here), str(here.parents[1] / "sdk/python")]

import economy  # noqa: E402
import measures  # noqa: E402, F401
import sporo_sim as sdk  # noqa: E402


@sdk.simulate
def simulate(tuned, player, seed):
    end = economy.play(tuned, player, seed)
    return {"open": end["open"], "unlocks": end["unlocks"]}


sdk.run(here.parent / "economy.sim.toml")
