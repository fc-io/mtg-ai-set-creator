# The pick order (superseded)

`pickorder.toml`, the Pick Order tab, its Limited default and Play
Booster packs, and the `pickorder` CLI were replaced by **print runs**:
[print-runs.md](print-runs.md).

Where things went:

- The list of cards and copies: a `proxies` run's `cards`; opening a set
  with a `pickorder.toml` moves it to `print/default.toml`, printing the
  same cards in the same order ([print-runs.md](print-runs.md#migration)).
- Limited default (1 · 2 · 6 per rarity): the `pool` kind, with the
  reasoning in [print-runs.md](print-runs.md#background-odds-and-pool-sizes).
- Print sheets: the `pool` kind's `order = "sheets"` ([print-sheets.md](print-sheets.md)).
- Play Booster packs: the `play-booster` kind, with draft and classic
  boosters and sealed beside it.
- `[print]`: each run's own `[print]`, the same keys minus `order`,
  `seed` and `packs`.
- The pick ranking (best pick first) is gone: nothing read it.
