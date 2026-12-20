# Sporo

[![CI](https://github.com/rey5137/sporo/actions/workflows/ci.yml/badge.svg)](https://github.com/rey5137/sporo/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache%202.0-blue.svg)](LICENSE)

Sporo balances the numbers in your game. It is for game designers who can code: card games, roguelike deckbuilders,
auto-battlers, game economies.

Balancing by hand is slow. You change a card, run a batch of seeded bot matches, read the table and change it again.
One play style gets fixed and another breaks. Sporo runs that loop for you and checks the result.

You bring a headless simulator of your game: it plays one match from a seed and returns the result. Then you write a
short setup file with three things:

- **Seed:** the numbers Sporo may change (the genes) and their ranges.
- **Habitat:** your simulator, your decks and your current numbers, which are the baseline to beat.
- **Pressure:** what is good (`thrive`): hard rules that must hold, and targets such as "every deck near a 50% win
  rate".

Sporo then:

- searches the numbers, season after season, with no hand tuning;
- keeps a best answer for every play style (a **niche**), not one winner for all;
- throws out any candidate that breaks a hard rule before it scores the rest;
- tests the winner against your current numbers on decks the search never saw;
- freezes the winner as a **fossil**: a small file that gives the same result, byte for byte, on every replay;
- tells you which numbers changed and where they came from (`why`, `diff`).

Nothing ships on its own. A fossil goes live only when you say yes.

The cost is the simulator: Sporo ships no game, so you write yours, with its bots. The
[habitat contract](docs/spec/concept/10-core-model.md) says what it must do.

Later versions aim at other users too: people who evolve code with an AI and want exact replay and a held-out test,
engineers tuning server settings who want a safe road to production, and teachers. The order is in
[the spec](docs/spec/SPEC.md).

> **Status: MVP 0, not started.** `mvp0/` holds a Python test of the search on one problem, card-game balance, with a
> small built-in game, before any of the Rust engine exists. Nothing here is usable yet, and you cannot plug in your own
> game until MVP 1.

## MVP 0 example

```toml
[habitat]
name = "CardGame"
input = "decks"
simulate = "bot_matches"
matches_per_season = 3480

[seed]
name = "Cards"
genes = [
  { name = "cost",    each = "creature", min = 0, max = 12 },
  { name = "attack",  each = "creature", min = 0, max = 12 },
  { name = "defense", each = "creature", min = 1, max = 12 },
]

[thrive]
must = [{ check = "cards_changed_at_most", value = 40 }]
less = [{ measure = "distance_from_50pct_win_rate", weight = 10 }]
```

The game is Legends of Code and Magic 1.2, and the numbers to beat are its published card values. The full file is
[`mvp0/examples/cardgame.toml`](mvp0/examples/cardgame.toml); it is brought in line with the spec
([`concept/12` §3](docs/spec/concept/12-setup-language.md)) in the first slice.

## Building

Requirements: Python 3.12+. [uv](https://docs.astral.sh/uv/) is the easiest way to get an environment.

```bash
cd mvp0
uv venv && uv pip install -e '.[dev]'
uv run ruff check . && uv run ruff format --check .
uv run pytest
```

From MVP 1 the engine is Rust (with Wasmtime); MVP 0 stays as the reference test.

## Documentation

- [Spec](docs/spec/SPEC.md): what Sporo is and does, rule by rule, with a routing table.
- [MVP plan](docs/plan/mvp-plan.md): how the current MVP splits into slices.
- [Code conventions](docs/code-conventions.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). Security issues: see
[SECURITY.md](SECURITY.md).

## License

[Apache License 2.0](LICENSE).
