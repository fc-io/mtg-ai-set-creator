# The pick order (superseded)

`pickorder.toml`, the Pick Order tab, its Limited default and Play
Booster packs, and the `pickorder` CLI were replaced by **print runs**:
[print-runs.md](print-runs.md).

Where things went:

- The list of cards and copies: a custom print run's `[sheet] cards`;
  opening a set with a `pickorder.toml` moves it to `print
  runs/default.toml`, printing the same cards in the same order
  ([print-runs.md](print-runs.md#migration)).
- Limited default (1 · 2 · 6 per rarity): the cube pool template, with
  the reasoning in [print-runs.md](print-runs.md#background-odds-and-pool-sizes).
- Print sheets: a print run's `order = "sheets"` ([print-sheets.md](print-sheets.md)).
- Play Booster packs: a booster file (`boosters/`) of type
  `play-booster`, collated from print runs, with draft and classic
  boosters and sealed grouping beside it.
- `[print]`: each run's own `[print]`, the same keys minus `order`,
  `seed` and `packs`.
- The old pick ranking (best pick first) is gone. The proposed draft
  simulator would [rank cards from actual picks](booster-draft-plan.md#5-pick-history-and-pick-order)
  without changing which copies go into a print run.
