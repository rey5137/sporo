"""The published numbers by tier number, and the genes that scale them (RFC 0002 §10, D-88)."""

import json
from pathlib import Path

PUBLISHED = json.loads(Path(__file__).with_name("numbers.json").read_text(encoding="utf-8"))
STEPS = (250, 287, 330, 379, 435, 500, 574, 660, 758, 871, 1000)
STEPS += (1149, 1320, 1516, 1741, 2000, 2297, 2639, 3031, 3482, 4000)
NO_CHANGE = 10
GENES = {
    "workers": {"cost": "cost_step", "rate": "rate_step"},
    "research": {"cost": "price_step", "reputation": "reputation_step"},
}


def start_values(tuned: dict, table: str, field: str) -> list[int]:
    """Start values in thousandths, by tier. A tier that the file leaves out keeps its published number."""
    tiers, gene = tuned.get(table, {}), GENES[table][field]
    return [
        row[field] * STEPS[tiers.get(str(tier), {}).get(gene, NO_CHANGE)]
        for tier, row in enumerate(PUBLISHED[table], 1)
    ]
