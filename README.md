# mtg-ai-set-creator

A native Rust app (GPUI) for designing Magic: The Gathering sets with an
AI agent. A set is a folder: `set.toml` plus one card per TOML file in
`cards/`. The files are the truth; the app shows them, edits them and
follows them as they change.

![A card open in Preview, with the file tree, the card's commands and art versions, and the agent panel](docs/screenshots/main.jpg)

## Features

**Workspace**

- A Zed-style window: the set's file tree on the left (with a filter over
  every file: art, cards, template, by file name, cards also by name, type
  line and rules text, art also by its card; new, duplicate, rename and
  delete), one tab per card, the agent panel on the right, a status bar.
  The tabs open last time open again.
- Tabs save themselves (500 ms after the last edit, and on tab switch,
  close and quit). There is no save command.

**Cards, preview and rendering**

- Every card is drawn as one finished image of a printed M15-style card by
  `crates/card_render`: our own marble frames per colour, gold and
  two-colour hybrid frames, tinted land frames, mana symbols, the set
  symbol in the rarity's colours, the legendary crown, P/T box,
  planeswalker loyalty abilities and shield, black/white/silver/borderless
  borders. Fonts are bundled, so a card renders the same on every
  machine.
- **Card templates**: every part of a card is a file in the set's
  `template/` folder: frame PNGs per colour, borders, masks, mana symbol
  SVGs, rarity gems, loyalty badges, fonts, text styles and layouts.
  Replace one, for example `template/frames/r/frame.png` or
  `template/symbols/r.svg`, and every card that uses it redraws live.
  Missing files come from the built-in default. New sets
  (`⌘⇧N`, `mtg-ai-set-creator init <dir>`) get the full default to edit
  ([docs/templates.md](docs/templates.md)).
- A card tab shows that image (Preview, zoom 40–300%) or the card's TOML
  (`⌘E`). The preview follows the TOML as you type; invalid TOML is
  reported and the last good card stays on screen.
- A Commands sidebar (`⌘⇧K`): the card's lints (modern templating, type
  line, P/T, costs, keywords; `docs/set-format.md`) with one-click fixes
  that change only the field they fix; zoom, duplicate, rename, move to
  Trash, export as PNG, and agent quick actions (fix lint issues, write
  flavor text, suggest an art prompt, balance check, make a variant).
- A layout overlay (`⌥⌘⇧L`) outlines every box of the layout and
  onion-skins a reference scan over the card, for tuning the layout.
- Rendered images are cached in memory and on disk, so a set opens with
  its cards at once.

**Art versions**

- Art matches cards by name: `art/serra_angel.png`, `art/Serra Angel –
  2.png`, `art/SERRA ANGEL—3.jpg`, … are versions 1, 2 and 3 of Serra
  Angel's art (any dash before the number; only ASCII letters and spaces
  of the names count). The sidebar shows them as thumbnails; a click
  picks the one shown, a "print" box per version picks the ones printed
  (a card's copies cycle through them), "+ Add version" adds the next.
- **Generate art** and **Generate 4** draw new versions with an image
  model: OpenAI or fal.ai with an API key, the signed-in Codex CLI (no API
  key: ChatGPT's image generation, about 25 s an image), local mflux, or
  placeholder gradients ([docs/art.md](docs/art.md)). The sample set's
  `serra_angel-4`, `lightning_bolt-4` and `llanowar_elves-2` were drawn by
  Codex.

**Live file watching**

- Changes from anywhere (another editor, `git checkout`, the agent,
  Finder) show up at once: the file tree, open tabs, the set overview,
  art and thumbnails. A card whose file is deleted keeps its tab, marked,
  with "Restore file".

**Set overview** (`⌘⇧O`)

- Card count, rarities, colours, mana curve and creatures at common
  against the set's targets (`[targets]` in `set.toml`), each marked under,
  on or over target.
- A colour × rarity skeleton with empty slots highlighted, each colour's
  common curve, the draft archetypes (signpost uncommon, commons tagged)
  and every card's lints.
- Every card in collector-number order, badged with its lints.
  "Renumber cards" numbers them by colour, then type, then name; "✦ Fill
  skeleton gaps" asks the agent for cards for the biggest gaps.

![The set overview](docs/screenshots/overview.jpg)

**Agent**

- A chat that designs new cards and reworks existing ones, through the
  local **Codex CLI** (the default), the **Claude Code CLI**, or a
  **stub** that works without either (`MTG_AGENT=codex|claude|stub`).
  The agent answers with actions (create, update, open a card) that the
  app applies and lists as chips under the reply. See
  [docs/agent.md](docs/agent.md).

![The agent after designing a card](docs/screenshots/agent.jpg)

**Export**

- A Cockatrice custom card database (`export/<CODE>.xml`, `⌘⇧E`) and
  print-size card images (744 × 1039 PNG, about 300 dpi, transparent
  corners) in `export/images/`, from the File menu or the command line.

**Pick order and printing**

- `pickorder.toml` at the set root lists the cards in pick order for
  limited, with how many copies of each to print (by default every card
  4×, by file name). The app appends new cards, follows renames and drops
  deleted cards. Format: [docs/pickorder.md](docs/pickorder.md).
- The Pick Order tab (`⌘⇧R`, the overview's "Pick order", or the file in
  the tree) lists the cards with thumbnails: drag to reorder (or move
  buttons), − / + for copies, paper, bleed, gap, crop marks and card
  backs, Reset to default, and **Limited default (1R · 2U · 6C)**: every
  rare and mythic once, uncommons 2×, commons 6×, basic lands 0, ordered
  mythic → rare → uncommon → common (multipliers in `[limited]`, shown
  with the copies and pages before it replaces the list; also
  `mtg-ai-set-creator pickorder <set-dir> --limited|--default`). Its
  **Print preview** shows the pages as they
  print (9-up, each card `count` times, without paper or bleed): drag a
  card to move it with all its copies, hover for its name, count and
  − / +, click to open it. `⌘E` goes List → Print preview → TOML.
- Print… (`⌘P`) writes a print-ready PDF in exactly that order and count:
  9 cards a page on A4 or US Letter at exactly 63 × 88 mm, from 600 dpi
  renders, with optional bleed, crop marks, gaps and mirrored card backs
  for duplex, and opens it in Preview to print.

## Running

Needs Rust (edition 2024). macOS is the tested platform.

```bash
script/run                  # build and open the set used last (else examples/sample-set)
script/run --release        # optimised build
script/run path/to/my-set   # open another set folder (created if missing)
```

To switch sets, click the set's name in the title bar or press `⌃R`
(or `⌥⌘O`): a picker of recent sets (fuzzy search; name, code, card count,
path) plus Open Folder… and New Set…; `↵` switches in this window, `⌘↵`
opens the set in a new window. File ▸ Open Recent lists them too. Each set
comes back with the tabs and agent chat it had. `⌘O` opens any set folder.
Headless exports:

```bash
mtg-ai-set-creator export-cockatrice <set-dir> [out.xml]
mtg-ai-set-creator render <set-dir>     # card images, then the database
mtg-ai-set-creator print <set-dir> [--paper a4|letter] [--bleed mm] [--crop-marks] [--backs] [--out file.pdf]
```

## The card format

```toml
name = "Serra Angel"
mana_cost = "{3}{W}{W}"
type_line = "Creature — Angel"
rarity = "uncommon"
collector_number = "002"
rules_text = "Flying\nVigilance"
flavor_text = "Born with wings of light and a sword of faith, this angel embodies the virtues of the Serra."
power = "4"
toughness = "4"
```

The frame colour follows the mana cost and type line unless `color` is
set, and the art is the image in `art/` named after the card unless
`art` names one. Fields the app doesn't know are kept. All fields, `set.toml` and
art versions: [docs/card-format.md](docs/card-format.md).

![The same card as TOML](docs/screenshots/toml.jpg)

## Shortcuts

| Keys | Action |
| --- | --- |
| `⌘E` | Card tab: Preview / TOML; Pick Order tab: List → Print preview → TOML |
| `⌘+` (`⌘=`) / `⌘−` / `⌘0` | Zoom the card preview or the pick order's print preview in / out / to 100% |
| `⌘⇧K` | Show or hide the card's Commands sidebar |
| `⌘N` | New card |
| `⌘⇧N` | New set (a folder with set.toml, cards/, art/ and the card template) |
| `⌘⇧O` | Set overview |
| `⌘B` | Toggle the project panel |
| `⌘R` | Toggle the agent panel |
| `⌘⇧A` | Focus the agent's input |
| `⌘⇧E` | Export to Cockatrice |
| `⌘⇧R` | Pick Order tab (creates `pickorder.toml` if missing) |
| `⌘P` | Print… (the PDF, in pick order) |
| `⌘O` | Open a set folder |
| `⌃R` / `⌥⌘O` | Switch set (recent sets; `⌘↵` opens one in a new window) |
| `⌘W` | Close the tab |
| `⌘⇧]` / `⌘⇧[`, `⌃Tab` / `⌃⇧Tab` | Next / previous tab |
| `⌥⌘⇧L` | Toggle the layout overlay |
| `⌥[` / `⌥]` | Overlay's reference scan less / more opaque |
| `⌘Q` | Quit (writes unsaved edits first) |

![Jace at 150%](docs/screenshots/planeswalker.jpg)

## card-render

The renderer has a CLI of its own, with no window:

```bash
cargo run -p card_render --release --bin card-render -- \
  examples/sample-set /tmp/renders --sheet /tmp/renders/sheet.png [--scale 2] [--columns 4] [card …]
```

It writes `<out-dir>/<card>.png` for every card (or the named ones) and,
with `--sheet`, a contact sheet; `--symbols file.png` draws every mana
symbol. Cards are drawn with the set's `template/` over the default.
`card-render bake-template <dir>` writes the default template (how
`template-default/` is made). Golden tests: `cargo test -p card_render`.

![A contact sheet from card-render](docs/screenshots/sheet.jpg)

## Project layout

```
crates/
├── card/         the model, no GPUI: cards and sets as TOML, mana, the
│                 project folder, file writes, placeholder art
├── card_render/  draws a card as one image (tiny-skia, cosmic-text, resvg),
│                 no GPUI, composed from a card template (template-default/
│                 built in: frames, symbols, fonts, layouts); golden tests,
│                 the card-render CLI (and bake-template)
├── print/        print-ready PDFs in pick order (pdf-writer), no GPUI
└── app/          the GPUI binary mtg-ai-set-creator: workspace, card tabs,
                  card images, set overview, agent backends and panel
examples/sample-set/  ten classic cards with generated placeholder art
```

`card` ← `card_render` ← `app`: the model and renderer never depend on
GPUI.

## Docs

- [docs/card-format.md](docs/card-format.md): the set folder and card fields
- [docs/pickorder.md](docs/pickorder.md): the pick order and printing
- [docs/set-format.md](docs/set-format.md): set targets and draft archetypes
- [docs/development.md](docs/development.md): running, architecture,
  saving and watching, the image cache, tests, offscreen screenshots
- [docs/card-rendering.md](docs/card-rendering.md): how cards are drawn
- [docs/templates.md](docs/templates.md): card templates: the folder, every
  file, making your own frame
- [docs/agent.md](docs/agent.md): agent backends and the action protocol
- [AGENTS.md](AGENTS.md): rules for contributors and coding agents
- [TODO.md](TODO.md): the roadmap (now, later, not doing)

![The layout overlay](docs/screenshots/overlay.jpg)

## Licences

The code is Apache-2.0. The default card template
(`crates/card_render/template-default/`, copied into new sets): the frame
images, masks, badges and gems are our own, generated by our code
(Apache-2.0; no WotC frame assets are used); Spectral, Crimson Pro and
Source Sans 3 are SIL OFL 1.1 (licences beside the fonts); the mana symbol
SVGs use glyphs of the Mana font by Andrew Gioia (SIL OFL 1.1,
`crates/card_render/assets/mana/`; the symbol shapes are Wizards of the
Coast's, used under the Fan Content Policy).

Sample cards use their real Oracle text for illustration; all art in the
repo is generated: placeholder gradients, and three versions drawn by
Codex's image generation. Magic: The Gathering is a trademark of
Wizards of the Coast; this project is unofficial and not affiliated with
or endorsed by Wizards of the Coast.
