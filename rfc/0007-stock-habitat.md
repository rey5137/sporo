# RFC 0007 — A third habitat outside games: stock reordering

- **Status:** accepted (2026-12-23, by the maintainer)
- **Affects:** R-RDM-05 (one exception), D-16, D-20; a new `habitats/stock/`. No change to the engine, the setup file or
  any public interface
- **Discussion:** to be opened

## Summary

Add a third habitat that tunes the reorder rule of a fresh-food shop on real sales data. It shows whether Sporo is useful
outside games. Work starts only after the card and economy proofs are finished, and goes on only if a pilot shows enough
room to win.

## Motivation

Both habitats so far are games. They cannot show whether the search, the gates and the promotion test carry over to
another field.

Stock reordering is a fair first try. It is easy to explain, it is quick to simulate, its limits make natural gates, and
an order changes demand much less than a price does. Public data with a clear licence exists.

R-RDM-05 chooses test habitats in the audience order of `SPEC.md` §0. Shop owners are "not a direct user" there, so this
habitat needs an exception. It would be **one exception for one habitat**: the audience order stays, and this habitat is
never an exit criterion of an MVP.

## Design

**What evolves.** The numbers of a reorder rule: cover days, safety stock, and weights for weekday, promotion, holiday
and weather. The rule may use only what is known when the order is placed.

**The score.** The relative cost saved against the baseline on the same store, so 0.05 means 5% lower cost. The cost is
waste plus lost sales.

**The baseline.** A standard base-stock rule, tuned on the same train data with the same budget as Sporo. Beating an
untuned rule would prove nothing. The report also shows random search and one plain tuner on the same genes.

**The data.** [FreshRetailNet-50K](https://huggingface.co/datasets/Dingdong-Inc/FreshRetailNet-50K): 50 000 store and
item series from 898 stores over 90 days, with hourly sales and hourly out-of-stock marks. Its card gives the licence as
CC BY 4.0. The full file is a download pinned by revision and SHA-256. The repo holds at most a small credited subset
for tests.

**Demand.** Sales are too low when a shelf was empty. A fixed rule estimates demand for those hours from the same item's
in-stock hours. The report repeats the result on days with no empty shelf. If the two disagree, no gain is claimed.

**Assumed numbers.** The data has no costs, lead times or shelf lives. These are declared before any search:

| Number | Main value | Also reported |
|---|---|---|
| Shortage cost / (shortage + waste cost) | 0.90 | 0.80 and 0.95 |
| Lead time | 1 day | 2 and 3 days |
| Shelf life | 1 day | 3 days |

The maintainer accepted these values with this RFC. They are assumptions, not measured facts. Every declared case is
reported, not the best one.

**Train and hidden cases.** One case is one store with all its items. Train uses about 600 stores in days 1 to 60. The
hidden set uses about 300 other stores in days 61 to 90, with the first 7 days as warm-up.

**Steps, each with a stop:**

1. **Known answer.** Run the search on small published stock problems whose best cost is known. Stop if it does not come
   close.
2. **Pilot, on train stores only.** Measure the noise and the room above the tuned baseline. Stop if the room is under
   about 8%. With noise of 0.2 a store, a true gain of 8% needs about 275 hidden stores and a gain of 6% about 2 500,
   which is more than the data has.
3. **Freeze** the data hash, demand rule, costs, baseline, gates and sample size.
4. **Search, then one promotion test,** which the maintainer approves first.

## Determinism and safety

The simulator replays fixed data, uses integers for stock and cost, and makes no network call. The download is a separate
step before a run. The demand rule and the baseline never see the hidden stores (INV-2). The gates run before the score
(INV-3).

## Compatibility

Nothing changes for existing setup files, plans, stores or fossils.

## Alternatives

- **Do nothing.** Sporo stays a tool shown only on games.
- **Cache settings on recorded traffic.** It needs no assumed costs and serves audience 3, so it needs no exception. But
  it says nothing about fields outside software. It is the next choice if the pilot stops this habitat.
- **M5 (Walmart sales).** Longer history, but no out-of-stock marks, and its licence terms are not yet confirmed.
- **Made-up demand only.** On steady demand, simple tuned rules are already close to the best possible cost, so there is
  little left to win.

## Limits

One spring season of one grocer. A pass would not show a gain in other seasons, countries or shops. Sales in the data are
scaled by an unknown factor, so the result is a relative cost, not money.

## Unresolved questions

- Whether the minimum gain stays 0.05. This RFC keeps it.
- What to publish if Sporo only matches a plain tuner. This RFC proposes to report that as it is.
