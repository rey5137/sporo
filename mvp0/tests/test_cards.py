"""Step 1, published cards and distribution (R-M0-14)."""

import os
import shutil
import subprocess
import tomllib
from collections import Counter
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile

from sporo0.locm import load_cards

ROOT = Path(__file__).resolve().parents[1]


def test_sim_published_cards():
    """AC-M0-19: every creature has its published values within the setup bounds."""
    published = (ROOT / "sporo0/locm/cardlist.txt").read_bytes()
    assert sha256(published).hexdigest() == "a1354ef712812729ff7b7f9b9da032b38b0e9f2a434cfe5323cc67feb20d60b5"
    cards = load_cards()
    assert [card.id for card in cards] == list(range(1, 161))
    assert Counter(c.kind for c in cards) == {"creature": 116, "itemGreen": 24, "itemRed": 12, "itemBlue": 8}
    setup = tomllib.loads((ROOT / "examples/cardgame.toml").read_text())
    baseline = tomllib.loads((ROOT / setup["thrive"]["baseline"]).read_text())
    assert baseline["creatures"] == {
        str(c.id): {"cost": c.cost, "attack": c.attack, "defense": c.defense} for c in cards if c.kind == "creature"
    }
    for values in baseline["creatures"].values():
        for gene in setup["seed"]["genes"]:
            assert gene["min"] <= values[gene["name"]] <= gene["max"]


def test_sim_wheel_includes_cards(tmp_path):
    """AC-M0-19: the built wheel ships the unmodified list and both notices."""
    if "SPORO_WHEEL_DIR" in os.environ:
        wheels = Path(os.environ["SPORO_WHEEL_DIR"])
    else:
        # Build outside the checkout so even a failed build leaves no package files behind.
        wheels = tmp_path / "dist"
        shutil.copytree(ROOT / "sporo0", tmp_path / "sporo0")
        for name in ("pyproject.toml", "README.md"):
            shutil.copy(ROOT / name, tmp_path)
        subprocess.run(["uv", "build", "--offline", "--wheel"], cwd=tmp_path, check=True, timeout=60)
    (wheel,) = wheels.glob("sporo0-*.whl")
    with ZipFile(wheel) as archive:
        for name in ("cardlist.txt", "LICENSE", "SOURCE.md"):
            member = f"sporo0/locm/{name}"
            assert archive.read(member) == (ROOT / member).read_bytes()
