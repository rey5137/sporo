"""Plain text comparisons of fossil genes and train results."""

from . import config, fossil, judge
from .inputs import STYLES
from .locm import load_cards
from .streams import genome_hash


def _baseline(record: fossil.Fossil) -> judge.Genes:
    for genes in (record.genes, *record.birth.parent_values):
        if genome_hash(genes).hex() == record.baseline_genome_hash:
            return genes
    baseline = tuple(config.Values(c.cost, c.attack, c.defense) for c in load_cards() if c.kind == "creature")
    if genome_hash(baseline).hex() != record.baseline_genome_hash:
        raise ValueError("baseline genes differ from fossil")
    return baseline


def why(record: fossil.Fossil) -> str:
    baseline = _baseline(record)
    parents = record.birth.parent_values
    lines = [] if parents else [f"{record.birth.kind} (no parents)"]
    changed = original = 0
    for i, card in enumerate(record.genes):
        for name in ("cost", "attack", "defense"):
            value = getattr(card, name)
            base = getattr(baseline[i], name)
            sources = [getattr(parent[i], name) for parent in parents]
            differs_from_parents = any(source != value for source in sources)
            if value == base and not differs_from_parents:
                continue
            changed += differs_from_parents
            original += value != base
            columns = "".join(f" parent{j}={source}" for j, source in enumerate(sources, 1))
            lines.append(f"genes[{i}].{name}{columns} fossil={value} baseline={base}")
    lines.extend([f"changed from parents: {changed}", f"changed from baseline: {original}"])
    return "\n".join(lines)


def _train(a: fossil.Train, b: fossil.Train) -> list[str]:
    rates = [[r.wins / r.matches for r in t.result.records] for t in (a, b)]
    lines = []
    for i in range(max(map(len, rates))):
        left, right = (repr(row[i]) if i < len(row) else "n/a" for row in rates)
        lines.append(f"deck {i} win rate: {left} -> {right}")
    for name, x, y in zip(("overall", *STYLES), (a.overall, *a.styles), (b.overall, *b.styles), strict=True):
        lines.append(f"{name} score: {x.value!r} -> {y.value!r}")
    return lines


def diff(a: fossil.Fossil, b: fossil.Fossil) -> str:
    lines = ["winner", *_train(a.winner, b.winner)]
    if a.baseline != b.baseline or a.baseline_genome_hash != b.baseline_genome_hash:
        lines.extend(["baseline", *_train(a.baseline, b.baseline)])
    return "\n".join(lines)
