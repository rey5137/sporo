"""The `sporo0` command: `inputs` (D-49), `run`, `why` and `diff` (R-M0-06, R-M0-09)."""

import sys
from pathlib import Path


def main(argv: list[str] | None = None) -> int:
    if (sys.argv[1:] if argv is None else argv) == ["inputs"]:
        from .generate import regenerate

        regenerate(Path("data"))
        return 0
    print("sporo0: not implemented yet (MVP 0)", file=sys.stderr)
    return 2
