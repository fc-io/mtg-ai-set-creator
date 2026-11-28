# Magic Set Editor fixtures

Real `.mse-set` files saved by Magic Set Editor, for `crates/mse/tests`.
Each `set` file is byte for byte as MSE wrote it. Card art isn't included:
where a package had images, each one was swapped for an 8 × 6 PNG
placeholder with the same file name (`image12`), so importing still
extracts images. Set symbols (`.mse-symbol`) are as MSE wrote them:
Monster Hunter's is in its package (`symbol6.mse-symbol`), and four are in
`symbols/` on their own.

| File | MSE | Cards | Source | License |
| --- | --- | --- | --- | --- |
| `pirate-set.mse-set` | 0.3.8 file format (keys with spaces: `casting cost`), `m15`, planeswalkers, custom keywords | 249 | [zturchan/pirate-set](https://github.com/zturchan/pirate-set), `Pirate Set.mse-set` | Apache-2.0 |
| `hunter-x-hunter.mse-set` | 2.0.2, `m15-altered`, lands with `<sym-auto>` and `<kw-a>` tags | 41 | [Tyshap/Custom-Magic-Sets](https://github.com/Tyshap/Custom-Magic-Sets), `Hunter Hunter/HunterxHunterSet.mse-set` | CC0-1.0 |
| `monster-hunter.mse-set` | 2.0.2, modal double-faced cards (`m15-mainframe-dfc`), sagas (`m15-saga`), 88 images (placeholders) | 90 | [Tyshap/Custom-Magic-Sets](https://github.com/Tyshap/Custom-Magic-Sets), `Monsster Hunter/Monster Hunter Entering New Age.mse-set` | CC0-1.0 (the art, not included, isn't the author's) |
| `will-wurzel.mse-set` | 2.0.2, one card with an image (placeholder), `masterpiece` rarity, card styling | 1 | [Tyshap/Custom-Magic-Sets](https://github.com/Tyshap/Custom-Magic-Sets), `My Personal Shit/My Personal Shit.mse-set` | CC0-1.0 (the art, not included, isn't the author's) |
| `sample-set-export.mse-set` | Exported by this app from `sample-set/` (a copy of `examples/sample-set`'s `set.toml` and card files, without art): the golden file that pins the export format | 36 | this repository | Apache-2.0 |

| `symbols/monster-hunter.mse-symbol` | 0.3.5 symbol format: 40 shapes, `merge` and `subtract`, curves | — | [Tyshap/Custom-Magic-Sets](https://github.com/Tyshap/Custom-Magic-Sets), `Monsster Hunter/Monster Hunter Entering New Age.mse-set`, `symbol6.mse-symbol` | CC0-1.0 |
| `symbols/godspine.mse-symbol` | `overlap`, `merge`, `border` shapes | — | [Tyshap/Custom-Magic-Sets](https://github.com/Tyshap/Custom-Magic-Sets), `MSE Community Sets/Godspine/Godspine.mse-set`, `symbol3.mse-symbol` | CC0-1.0 |
| `symbols/card-coliseum.mse-symbol` | a reflection symmetry holding `merge`, `overlap` and `border` shapes | — | [Tyshap/Custom-Magic-Sets](https://github.com/Tyshap/Custom-Magic-Sets), `MSE Competitions/Card Coliseum.mse-set`, `symbol1.mse-symbol` | CC0-1.0 |
| `symbols/mse-survivor-6.mse-symbol` | `border` over merged shapes | — | [Tyshap/Custom-Magic-Sets](https://github.com/Tyshap/Custom-Magic-Sets), `MSE Competitions/MSE Survivor Season 6 File.mse-set`, `symbol1.mse-symbol` | CC0-1.0 |

The pirate set ([zturchan/pirate-set](https://github.com/zturchan/pirate-set))
has no set symbol. Downloaded 2026-11-28. The golden file is written again with
`MSE_BLESS=1 cargo test -p mse --test export`.
