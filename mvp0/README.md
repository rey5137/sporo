# sporo0 — MVP 0

A game designer tunes card numbers by hand: change a card, run seeded bot matches, read the win rates, repeat. This
small Python test asks one question before the Rust engine is built: can a search do that job better than the numbers a
game's designers published, and prove it on decks it never saw?

The card game here is built in: Legends of Code and Magic 1.2, with its own small battle engine. You cannot plug in your
own game yet; that comes with MVP 1. `sporo0/sim.py` holds the simulator: one match from one seed, the same result every
time. The spec is [`docs/spec/mvp0/30-python-test.md`](../docs/spec/mvp0/30-python-test.md) and the slices are in
[`docs/plan/mvp-plan.md`](../docs/plan/mvp-plan.md).

| Path | Holds |
|---|---|
| `sporo0/config.py` | reads the TOML setup file |
| `sporo0/sim.py` | the habitat: bot matches with a fixed seed |
| `sporo0/body.py` | `plan(input, senses)` for card-game balance |
| `sporo0/judge.py` | gates, normalized scores, baseline, paired test |
| `sporo0/search.py` | seasons, breed, mutate, a pyribs archive per niche |
| `sporo0/fossil.py` | writes and reads fossil TOML files |
| `sporo0/cli.py` | `sporo0 run`, `why`, `diff` |
| `examples/cardgame.toml` | the setup file |
| `examples/baseline_cards.toml` | the published creature values |
| `data/train/` | inputs the search may use |
| `data/promotion/` | inputs used only to decide a fossil |
| `fossils/` | one TOML file per fossil, kept in git |
