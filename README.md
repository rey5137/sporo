# Sporo

[![CI](https://github.com/rey5137/sporo/actions/workflows/ci.yml/badge.svg)](https://github.com/rey5137/sporo/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache%202.0-blue.svg)](LICENSE)

A framework where programs live. You do not write the program: you write the world it must live in, and the engine
grows, tests and keeps the best programs, season after season.

You write three things in a short setup file:

- **Seed:** a small list of genes. The program grows from it.
- **Habitat:** the input data, the limits (time, memory, money) and the food (real use).
- **Pressure:** what is good, what is bad, and your complaints.

The engine grows many candidates, runs them on saved inputs, keeps the best of each niche, and freezes a winner as a
**fossil**: a frozen copy that runs the same way every time. Only a fossil the owner approved ever works with real
users. See [the overview](docs/overview.md).

> **Status: MVP 0, not started.** `mvp0/` holds a Python test of the search on one problem, card-game balance, before
> any of the Rust engine exists. Nothing here is usable yet.

## MVP 0 example

```toml
[habitat]
name = "CardGame"
input = "decks"
simulate = "bot_matches"
matches_per_season = 10000

[seed]
name = "Cards"
genes = [
  { name = "attack", each = "card", min = 1, max = 10 },
  { name = "cost",   each = "card", min = 1, max = 8 },
]

[thrive]
must = ["every cost between 1 and 8"]
less = [{ measure = "distance_from_50pct_win_rate", weight = 10 }]
```

The full file is [`mvp0/examples/cardgame.toml`](mvp0/examples/cardgame.toml).

## Building

Requirements: Python 3.12+. [uv](https://docs.astral.sh/uv/) is the easiest way to get an environment.

```bash
cd mvp0
uv venv && uv pip install -e '.[dev]'
uv run ruff check . && uv run ruff format --check .
uv run pytest
```

From MVP 1 the engine is Rust (with Wasmtime); MVP 0 stays as the reference test.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). Security issues: see
[SECURITY.md](SECURITY.md).

## License

[Apache License 2.0](LICENSE).
