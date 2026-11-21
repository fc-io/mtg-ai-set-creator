# Command line

The app's binary, `mtg-ai-set-creator`, opens a window unless its first
argument names a subcommand; the subcommands work without a window.
Arguments are parsed in `crates/app/src/main.rs` and the `*_cli.rs` files
beside it. `mtg-ai-set-creator help` (or `-h`, `--help`) prints the usage
line.

From a checkout, run it with `cargo run -p app -- <args>` (or
`script/run <set-dir>` for the window), or use the built
`target/debug/mtg-ai-set-creator` / `target/release/mtg-ai-set-creator`.

## Opening a set

```bash
mtg-ai-set-creator [<set-dir>]
```

Opens the set folder in a window, creating `card/` (and a default
`pickorder.toml`) if it has none. Without an argument it opens the set used
last (the first in `recent.toml` whose folder is still there), else
`examples/sample-set` from the checkout it was built in. More on running
and switching sets: [development.md](development.md#running).

## `init`

```bash
mtg-ai-set-creator init <dir> [--name <name>] [--code <code>]
```

Makes a new set project in `<dir>`: `set.toml` (with the name and code
given), `card/`, `card art/`, `pickorder.toml` and the full default card
template in `<dir>/template/` to edit ([templates.md](templates.md)). In
the app: File ▸ New Set… (`⌘⇧N`).

## `export-cockatrice`

```bash
mtg-ai-set-creator export-cockatrice <set-dir> [out.xml]
```

Writes a Cockatrice custom card database, by default
`<set>/export/<CODE>.xml`; cards that don't parse are skipped with a note
on stderr. In the app: File ▸ Export to Cockatrice (`⌘⇧E`). The format:
[development.md](development.md#exporting).

## `render`

```bash
mtg-ai-set-creator render <set-dir>
```

Draws every card at 744 × 1039 (about 300 dpi) to
`<set>/export/images/<card>.png`, then rewrites the Cockatrice database
with `picurl`s pointing at them. In the app: File ▸ Export Card Images.

## `print`

```bash
mtg-ai-set-creator print <set-dir> [--paper a4|letter] [--bleed mm] [--gap mm] \
  [--crop-marks | --no-crop-marks] [--backs] [--order pick|sheets|packs] [--packs n] [--seed n] \
  [--out file.pdf]
```

Writes the print-ready PDF in the file's print order (the pick order,
print sheets or Play Booster packs), 9 cards a page at 63 × 88 mm, by
default to `<set>/export/print/<CODE>-<paper>.pdf`. The flags override
`pickorder.toml`'s `[print]` table:

| Flag | Meaning |
| --- | --- |
| `--paper a4\|letter` | Paper size |
| `--bleed mm` | Bleed around each card, in millimetres |
| `--gap mm` | Gap between cards, in millimetres |
| `--crop-marks` / `--no-crop-marks` | Draw crop marks or not |
| `--backs` | Add mirrored card-back pages for duplex printing (double-faced cards show their backs there) |
| `--order pick\|sheets\|packs` | Print in the list's order, in print sheets (rarity runs striped by colour, [print-sheets.md](print-sheets.md)), or as Play Booster packs (counts ignored, [pickorder.md](pickorder.md#play-booster-packs)) |
| `--packs n` | How many packs, 1–999 (implies `--order packs`) |
| `--seed n` | The seed print sheets or packs are shuffled by (alone, implies `--order sheets` unless the file already prints sheets or packs) |
| `--out file.pdf` | Where to write the PDF |

In the app: Print… (`⌘P`). The order, counts and settings:
[pickorder.md](pickorder.md).

## `pickorder`

```bash
mtg-ai-set-creator pickorder <set-dir> [--limited | --default | --packs n] [--dry-run]
```

Without a flag, prints what `pickorder.toml` holds (cards, copies,
double-faced cards' backs and pages counted as the PDF prints them, as
the Pick Order tab does; print order) and any warnings. `--limited` rewrites its list as the Pick Order tab's
**Limited default** does (rares and mythics 1×, uncommons 2×, commons 6×,
basic lands 0, ordered by rarity, printed in print sheets with a new
seed), `--default` as **Reset to default** does (every card 4×, by file
name, printed in that order), `--packs n` as **Play Booster packs…** does
(`[print] order = "packs"`, `packs = n`, a new seed; the list stays);
comments and the other settings are kept. `--dry-run` shows the result without writing it.
[pickorder.md](pickorder.md#the-limited-default)

## `generate-art`

```bash
[MTG_ART=codex] mtg-ai-set-creator generate-art <set-dir> <card.toml> [n] [--face <n>]
[MTG_ART=codex] mtg-ai-set-creator generate-art <set-dir> --missing [--dry-run] [--parallel N]
```

Draws `n` (1 to 4, default 1) new versions of the card's art with the art
backend the app would pick (the art backend setting, or `MTG_ART`), written as the next free
`card art/<card>-<n>.png`; the card keeps its art. `<card.toml>` is a path or a
file name in `card/` (`cards/` and `art/` in an older set:
[card-format.md](card-format.md#older-folder-names)). `--face 2` draws a card's second face instead (a
double-faced card's back, a split card's right half), named after that
face ([card-format.md](card-format.md#layouts-and-faces)); the art's shape
follows the face's layout (a saga's is tall, a battle's wide). Backends
and their settings: [art.md](art.md).

`--missing` draws one image for every card (and face) without real art
(none, only placeholders, or a missing file; not cards with a
`card_image`), `N` at a time (1 to 8, default `MTG_ART_PARALLEL` or 2),
and makes each its card's art. `--dry-run` only lists them, with the
backend and an estimate. Exits with 1 if any card got no art
([art.md](art.md#art-for-every-card-without-art)).

## Developer binaries

### `card-render`

```bash
cargo run -p card_render --release --bin card-render -- <set-dir> <out-dir> \
  [--scale 1|2] [--sheet <file.png>] [--columns <n>] [--symbols <file.png>] \
  [--repeat <n>] [--art <path>] [card-file-stem …]
cargo run -p card_render --release --bin card-render -- bake-template <dir>
```

Draws every card (or the named ones, in that order) to
`<out-dir>/<stem>.png` with the set's `template/` over the default, and a
double-faced card's back to `<stem>-back.png` (on the sheet after its
front).

| Flag | Meaning |
| --- | --- |
| `--scale 1\|2` | 744 × 1039 or 1488 × 2078 |
| `--sheet <file.png>` | Also a contact sheet of the cards at half size |
| `--columns <n>` | Cards across the contact sheet |
| `--symbols <file.png>` | Also the mana symbol test sheet |
| `--repeat <n>` | Draw each card n times and report the last, for timing |
| `--art <path>` | Draw this art (relative to the set) on every card |

`bake-template <dir>` writes the default card template into `<dir>` (how
`crates/card_render/template-default/` is made; [templates.md](templates.md#how-the-default-was-made)).

### `gen-placeholder-art`

```bash
cargo run -p card --bin gen-placeholder-art -- <set-dir> [--force] [--versions N] [card ...]
```

Draws gradient placeholder art for every card without art; `--force`
redraws all, `--versions N` also draws versions 2 to N, and card file
names limit it to those cards ([development.md](development.md#placeholder-art)).

## Environment variables

Developer overrides. Everything a user changes is in the Settings tab
(`⌘,`, [settings.md](settings.md)); each setting's variable below wins
over it when set and not empty (**environment > settings.toml >
default**), for development, tests and one-off runs. The tab marks a
value an environment variable overrides.

| Variable | What it overrides | Docs |
| --- | --- | --- |
| `MTG_AGENT` | Agent backend: `auto`, `codex`, `claude` or `stub` | [agent.md](agent.md) |
| `MTG_CODEX_BIN`, `MTG_CODEX_MODEL` | The Codex CLI and its model | [agent.md](agent.md) |
| `MTG_CLAUDE_BIN`, `MTG_CLAUDE_MODEL` | The Claude CLI and its model | [agent.md](agent.md) |
| `MTG_ART` | Art backend: `auto`, `openai`, `fal`, `codex`, `mflux`, `placeholder` | [art.md](art.md) |
| `MTG_ART_PARALLEL` | Images drawn at once (a batch's cards, Codex runs) | [settings.md](settings.md#every-setting) |
| `OPENAI_API_KEY`, `FAL_KEY` | API keys for art (else the Keychain) | [settings.md](settings.md#api-keys) |
| `MTG_OPENAI_IMAGE_MODEL`, `MTG_ART_QUALITY`, `MTG_FAL_MODEL`, `MTG_CODEX_ART_MODEL`, `MTG_MFLUX_BIN`, `MTG_MFLUX_MODEL`, `MTG_MFLUX_STEPS` | Art backend settings | [art.md](art.md#backends) |
| `MTG_DEBUG_OVERLAY=1` | Start with the layout overlay on | [development.md](development.md#the-layout-overlay) |
| `MTG_RENDER_LOG=1` | Log every card image made, with times | [development.md](development.md#card-images) |
| `MTG_REOPEN_LAST=0`, `MTG_RECENT_MAX` | Reopening the last set; how many recent sets are kept | [settings.md](settings.md#every-setting) |

For tests and screenshots only (not settings):

| Variable | What it does | Docs |
| --- | --- | --- |
| `MTG_SETTINGS_FILE` | Use another `settings.toml` (and keep keys in a file beside it, not the Keychain) | [settings.md](settings.md#tests-and-screenshots) |
| `MTG_KEYS_FILE` | Keep API keys in this file, not the Keychain | [settings.md](settings.md#tests-and-screenshots) |
| `MTG_RECENT_FILE` | Use another `recent.toml` | [development.md](development.md#switching-sets) |
| `MTG_SCREENSHOT_STEPS` | Script offscreen screenshots (`screenshot` feature) | [development.md](development.md#tests) |
| `UPDATE_GOLDEN=1` | Accept new golden images in `cargo test -p card_render` | [development.md](development.md#tests) |
