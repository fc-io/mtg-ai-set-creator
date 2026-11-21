# Set projects and the card format

A set project is a folder:

```
my-set/
├── set.toml          # the set's metadata
├── pickorder.toml    # pick order for limited, and what to print (docs/pickorder.md)
├── cards/            # one card per file
│   ├── serra_angel.toml
│   └── …
└── art/              # images the cards point at (any path in the folder works)
    ├── serra_angel.png
    └── serra_angel-2.png # another version of its art (see "Art versions")
```

Every `cards/*.toml` file is one card. File names don't matter to the app
(the agent names new files after the card, `serra_angel.toml`), and files
starting with `.` are ignored.

## `pickorder.toml`

The order cards are picked in for limited (best first), which is also the
order they are printed in, with how many copies of each to print, and the
print settings:

```toml
cards = [
  "2 shivan_dragon",   # <copies> <card file in cards/, without .toml>
  "4 counterspell",
]

[print]
paper = "a4"           # or "letter"
bleed_mm = 0
crop_marks = true
```

Without the file, every card is printed four times in file-name order.
The format, the print settings and how the app keeps the file current:
[pickorder.md](pickorder.md).

## `set.toml`

```toml
name = "Sample Set"
code = "SMP"            # on the collector line
description = "Classic cards to try the editor on."
symbol = "symbol.svg"   # the set symbol, an SVG in the folder; left out, a cut gem
art_style = "Oil painting, dramatic light, muted palette"  # added to every card's art_prompt for generated art
```

All fields are optional; unknown fields are kept. A set can also have
targets (size, rarities, colours, curve, creature share) and draft
archetypes: see [set-format.md](set-format.md).

## A card

```toml
name = "Serra Angel"
mana_cost = "{3}{W}{W}"
color = "white"
border = "black"
type_line = "Creature — Angel"
rarity = "uncommon"
collector_number = "002"
art = "art/serra_angel.png"
art_prompt = "A radiant armoured angel with vast white wings descending through golden clouds"
artist = "Placeholder"
rules_text = "Flying\nVigilance"
flavor_text = "Born with wings of light and a sword of faith, this angel embodies the virtues of the Serra."
power = "4"
toughness = "4"
```

| Field | Card part | Notes |
| --- | --- | --- |
| `name` | Title bar | **Required.** |
| `mana_cost` | Mana symbols, top right | Symbols in braces: `{2}{W}{U}`, `{X}{R}`, hybrids `{G/W}` and `{2/W}`, Phyrexian `{W/P}` and `{G/U/P}`, colourless `{C}`, snow `{S}`. Rules text also knows `{T}`, `{Q}` and `{E}`. |
| `color` | Frame colour | `white`, `blue`, `black`, `red`, `green`, `multicolor` (or `gold`), `colorless`, `artifact`, `land`. Left out, it follows the mana cost and type line: lands get the land frame, two or more colours multicolor, colourless artifacts the artifact frame. |
| `border` | Outer border | `black` (default), `white`, `silver`, `borderless` (the frame runs to the card's edge and the art to the frame's sides). |
| `type_line` | Type line | Supertypes, types, an em dash, subtypes: `Legendary Creature — Dragon Wizard`. Legendary cards get a crown over the title bar. |
| `rarity` | Set symbol colour | `common` (black), `uncommon` (silver), `rare` (gold), `mythic` (orange-red), `special` (purple). Default `common`. |
| `set_symbol` | Set symbol | A path ending in `.svg` draws that symbol on this card instead of the set's `symbol`. |
| `collector_number` | Bottom line | A string or a number. |
| `art` | Art box | Image path relative to the project folder (PNG, JPEG, WebP, GIF). Missing files show `art_prompt` instead. |
| `card_image` | The whole card | A finished card image (a scan, an MSE or Card Conjurer export), relative to the project folder. When set, the renderer shows it scaled to the card's size (744 × 1039, rounded corners) instead of drawing a frame, and exports it as the card; use it for frames we don't draw (sagas, split cards, showcase frames). `art` stays the art window's picture. A missing file falls back to the drawn card. See `docs/card-rendering.md`. |
| `art_prompt` | — | What an image generator should draw for `art`. |
| `artist` | Bottom line | `Illus. <artist>`. |
| `rules_text` | Text box | One paragraph per line. Symbols in braces (`{T}: Add {G}.`) render as mana symbols. A paragraph starting with a loyalty cost (`+2:`, `−1:`, `0:`) gets a loyalty badge. A paragraph in parentheses is reminder text, in italics. |
| `flavor_text` | Text box, italic | Under a rule, after the rules text. |
| `power`, `toughness` | P/T box, bottom right | Strings or numbers; `*` works. The box shows when either is set. |
| `loyalty` | Loyalty box, bottom right | For planeswalkers; replaces the P/T box. |
| `archetype` | — | The draft archetypes the card is for, as colour pairs: `["WU"]` or `"WU"` ([set-format.md](set-format.md)). |

Multi-line text can use TOML's multi-line strings:

```toml
rules_text = """
+2: Look at the top card of target player's library.
0: Draw three cards, then put two cards from your hand on top of your library in any order."""
```

### Art versions

A card can have several versions of its art, as files beside each other
with the same name and a `-<number>` suffix:

```
art/serra_angel.png      # version 1 (no suffix)
art/serra_angel-2.png    # version 2
art/serra_angel-3.jpg    # version 3; any image format
```

The card's `art` names the version it uses. The card tab's sidebar shows
every version ("Art versions"); a click makes it the card's art, changing
only the `art` line of the file, and "+ Add version" copies the current
art to the next free number (`serra_angel-4.png`) and selects it — the
place a generated image will go. Only numbers from 2 count as versions,
so `angel-1.png` is a picture of its own (`card::art_versions`).

### Unknown fields

Fields the app doesn't know (a `watermark`, an `[ai]` table of notes) are
kept: the TOML view edits the file's text as it is, and when the agent
rewrites a card it writes them back after the known fields. A rewrite by
the agent does drop comments and reformats the file; edits in the TOML
view never do.

### Invalid files

A card whose TOML doesn't parse still opens. The TOML view shows the error
in its toolbar and the status bar, the tab title turns red, and the preview
keeps showing the last version that parsed. The text is still saved, so
the file on disk always matches the editor.
