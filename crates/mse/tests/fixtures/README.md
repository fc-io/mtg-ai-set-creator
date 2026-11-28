# Magic Set Editor fixtures

Real `.mse-set` files saved by Magic Set Editor, for `crates/mse/tests`.
Each `set` file is byte for byte as MSE wrote it. Card art isn't included:
where a package had images, each one was swapped for an 8 × 6 PNG
placeholder with the same file name (`image12`), so importing still
extracts images; set symbol files (`.mse-symbol`) were left out.

| File | MSE | Cards | Source | License |
| --- | --- | --- | --- | --- |
| `pirate-set.mse-set` | 0.3.8 file format (keys with spaces: `casting cost`), `m15`, planeswalkers, custom keywords | 249 | [zturchan/pirate-set](https://github.com/zturchan/pirate-set), `Pirate Set.mse-set` | Apache-2.0 |
| `hunter-x-hunter.mse-set` | 2.0.2, `m15-altered`, lands with `<sym-auto>` and `<kw-a>` tags | 41 | [Tyshap/Custom-Magic-Sets](https://github.com/Tyshap/Custom-Magic-Sets), `Hunter Hunter/HunterxHunterSet.mse-set` | CC0-1.0 |
| `monster-hunter.mse-set` | 2.0.2, modal double-faced cards (`m15-mainframe-dfc`), sagas (`m15-saga`), 88 images (placeholders) | 90 | [Tyshap/Custom-Magic-Sets](https://github.com/Tyshap/Custom-Magic-Sets), `Monsster Hunter/Monster Hunter Entering New Age.mse-set` | CC0-1.0 (the art, not included, isn't the author's) |
| `will-wurzel.mse-set` | 2.0.2, one card with an image (placeholder), `masterpiece` rarity, card styling | 1 | [Tyshap/Custom-Magic-Sets](https://github.com/Tyshap/Custom-Magic-Sets), `My Personal Shit/My Personal Shit.mse-set` | CC0-1.0 (the art, not included, isn't the author's) |
| `sample-set-export.mse-set` | Exported by this app from `sample-set/` (a copy of `examples/sample-set`'s `set.toml` and card files, without art): the golden file that pins the export format | 36 | this repository | Apache-2.0 |

Downloaded 2026-11-28. The golden file is written again with
`MSE_BLESS=1 cargo test -p mse --test export`.
