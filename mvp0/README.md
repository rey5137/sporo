# sporo0 — MVP 0

A small Python test that answers one question before the Rust engine is built: can the search beat a human on a real
problem? The problem is card-game balance; the baseline is hand-tuned card numbers. The steps are in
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
| `examples/baseline_cards.toml` | the hand-tuned numbers |
| `data/train/` | inputs the search may use |
| `data/promotion/` | inputs used only to decide a fossil |
| `fossils/` | one TOML file per fossil, kept in git |
