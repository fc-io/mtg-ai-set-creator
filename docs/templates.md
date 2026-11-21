# Card templates

Every visual part of a card comes from a **template**: a folder of
images, symbols, fonts and layout files, as in Magic Set Editor. A set's
own template is `<set>/template/`. `card_render` draws each card from that
folder, and anything the folder lacks comes from the default template built
into the app (`crates/card_render/template-default/`). So you can change
one thing, such as the red frame, the `{R}` symbol or the title font, by
replacing one file.

- **New sets** get a full copy of the default: File ▸ New Set… (⌘⇧N) or
  `mtg-ai-set-creator init <dir> [--name <name>] [--code <code>]`. Both
  make `set.toml`, `cards/` and `art/` and copy the template into
  `template/`.
- **Existing sets**: File ▸ Copy Default Card Template into Set copies the
  default into `template/`. Neither command ever overwrites a file that is
  already there, so you can also run it to get back a file you deleted.
- **A set without `template/`** uses the default as it is.
- **Live:** the app follows `template/` like every other file. If you save
  a frame, symbol, font, layout or `template.toml`, every card that uses it
  is drawn again (the render cache key includes a fingerprint of every
  file in `template/`). PNG and SVG files open in image tabs from the file
  tree.

`examples/sample-set/template/` is a full copy to experiment on.

## How a file is found

For every file a card needs, the renderer looks for
`<set>/template/<path>` first and then for `<path>` in the built-in
default. A file that is there but doesn't load (a broken PNG, an SVG that
doesn't parse, a font that isn't one) is skipped with a warning on stderr
(`card template …: frames/r/frame.png: …; using the default`), and the
default's is used instead. A broken template never stops a card from
being drawn.

`template.toml` and the layout files are **merged** over the default's,
key by key, so a set's `template.toml` can be as short as:

```toml
[text.title]
color = "#6a0d0d"
```

Arrays are replaced whole: if you write `[[layers]]`, give the complete
list. A file that doesn't parse is ignored with a warning, and the
default's is used.

## The folder

```text
template/
├── template.toml          the manifest: layers, masks, symbols, set symbol, text styles
├── layouts/
│   ├── m15.toml           where everything goes on a regular card
│   └── planeswalker.toml  the planeswalker frame (used for any Planeswalker)
├── frames/<key>/          one folder per frame key, the parts of that frame:
│   ├── frame.png          the frame body: the whole card, 1488 × 2078
│   ├── window.png         the art window's edge: bevel, pinline, shadow
│   ├── title.png          the title plate
│   ├── type.png           the type line plate
│   ├── textbox.png        the rules text box
│   ├── pt.png             the power/toughness plate
│   └── crown.png          the legendary crown
├── borders/               black.png white.png silver.png: the border round the frame
├── masks/
│   ├── split.png          the two-colour blend, left colour → right colour
│   └── pinline/<part>.png where each part's pinline is
├── symbols/               one SVG per mana symbol (w.svg, 2.svg, wu.svg, …)
│   └── small/             bolder versions of the line-drawn ones, for small sizes
├── set-symbol/            common.svg uncommon.svg rare.svg mythic.svg special.svg
├── loyalty/               shield.png plus.png minus.png zero.png
└── fonts/                 the TTFs and their licences
```

**Frame keys** (`frames/<key>/`): `w u b r g` (the five colours), `gold`
(multicolour), `colorless`, `artifact`, `land`. A card's key is its
frame: its `color` field if it has one, else `land` for lands, otherwise
the colours of its mana cost (see `Card::frame`). Borders: `black`,
`white`, `silver`. A `borderless` card has no border layer, and the frame
reaches to the card's edge.

## Resolution

Canonical card coordinates are **744 × 1039** (300 dpi), which is what
the layouts use. Images are drawn at **2×**: a whole-card image is
**1488 × 2078**, and a part image is twice its layout box (plus margins)
in each direction. A 1× render takes every image down to half (2 × 2
pixels averaged), and a 2× render uses them pixel for pixel. Images of
another size are scaled to fit, and part images keep their edges at
`slice` (nine-slice), so a plate that is taller in one layout keeps its
bevel. Any format the renderer reads works (PNG, JPEG, WebP, GIF), with
transparency where a layer needs it. `template.toml`'s `size` records the
whole-card size the images are drawn for.

## template.toml

```toml
name = "M15 (default)"
version = 1
size = [1488, 2078]

[layouts]
regular = "layouts/m15.toml"
planeswalker = "layouts/planeswalker.toml"

[frames]
split_mask = "masks/split.png"
```

### Layers

`[[layers]]`, bottom to top: the frame is these images stacked. The default:

| name | file | box | when | what it is |
|---|---|---|---|---|
| frame | `frames/{frame}/frame.png` | whole card | always | the marble body |
| border | `borders/{border}.png` | whole card | bordered | the border, with the frame's inner bevel |
| art | (the card's art) | `art` | always | cover-fitted into the art window |
| window | `frames/{frame}/window.png` | `art` | bordered | the art window's sunken edge and pinline |
| crown | `frames/{frame}/crown.png` | `title` | legendary | the legendary crown |
| title | `frames/{frame}/title.png` | `title` | always | the title plate |
| type | `frames/{frame}/type.png` | `type` | always | the type line plate |
| textbox | `frames/{frame}/textbox.png` | `rules` | always | the rules text box |
| pt | `frames/{frame}/pt.png` | `pt` | pt | the P/T plate |
| shield | `loyalty/shield.png` | `shield` | loyalty | the starting loyalty's shield |

Text, mana symbols, the set symbol, loyalty badges and the collector line
are drawn on top of the layers.

Each layer has these fields:

- `file`: the image. `{frame}` stands for the card's frame key and
  `{border}` for its border.
- `art = true`: draw the card's art here instead of a file.
- `box`: the layout box the image is placed on. One of `card`, `art`
  (`art.window`, or `art.borderless` on borderless cards), `title`
  (`title.plate`), `type` (`type_line.plate`), `rules` (`rules.panel`),
  `pt` (`pt.plate`), `shield` (`loyalty.shield`, or over the P/T box). If
  you leave it out, the image covers the whole card.
- `margin = [left, top, right, bottom]`: how far, in canonical pixels, the
  image reaches past the box, for shadows, bevels and the crown's arch.
- `slice = [left, top, right, bottom]`: the edges, in canonical pixels,
  that keep their size when the box isn't the image's shape (nine-slice).
  The middle stretches.
- `when`: `always` (the default), `bordered`, `borderless`, `legendary`,
  `pt` (the card has power and toughness and no loyalty), or `loyalty`.
- `pinline_mask`: an image the size of this layer's images whose alpha
  marks the pinline.
- `land_tint`: how strongly (0 to 1) a land's colour shows over the land
  frame in this layer.

### Two colours, and lands

How the layers' `{frame}` images combine depends on the card:

- **One colour**: the frame key's images.
- **Gold** (two colours, not hybrid): `gold`'s images. On top of them goes
  the left colour's image through the layer's `pinline_mask`, and then the
  right colour's through the pinline mask and `split_mask`. The result is
  gold plates with pinlines that run from one colour to the other, in the
  order cards print them (WU, UB, BR, RG, GW; WB, UR, BG, RW, GU).
- **Hybrid** (every coloured symbol is a hybrid of the two), and lands
  that make two colours: every `{frame}` layer is drawn in the left
  colour, and then in the right colour through `split_mask`.
- **Lands**: `land`'s image, with the colour of mana the land makes over
  it at the layer's `land_tint`, and the colour's pinline through the
  `pinline_mask` at full strength. A land that makes any colour is tinted
  `gold`, and one that makes only colourless mana is plain `land`.

`masks/split.png` is a whole-card alpha mask: transparent where the left
colour shows and opaque where the right colour does. The default fades
across the middle fifth.

### Loyalty

```toml
[loyalty]
plus = "loyalty/plus.png"     # +N abilities
minus = "loyalty/minus.png"   # −N
zero = "loyalty/zero.png"     # 0
badge_margin = [3, 10, 3, 10]
```

The badge images are placed on the layout's badge box (`badge_size`,
centred on `badge_x` and each ability's row) plus `badge_margin`. The cost
is drawn on the badge in the `loyalty` text style.

### Mana symbols

```toml
[symbols]
dir = "symbols"
small_below = 42
cost_shadow = { color = "#000000", offset = [-0.03, 0.08] }
text_rim = { color = "#00000073", width = 0.03 }
```

There is one SVG per symbol: `symbols/<code>.svg`, where the code is in
lower case with the slashes left out. For example: `w.svg`, `c.svg`,
`x.svg`, `s.svg`, `t.svg`, `q.svg`, `e.svg`, `0.svg` to `20.svg`,
`100.svg`, `infinity.svg`, hybrids `wu.svg` (also found as `uw`),
two-brid `2w.svg`, Phyrexian `wp.svg`, Phyrexian hybrid `wup.svg`. A
symbol with no file is drawn as `blank.svg`. The SVG is scaled so its
larger side is the symbol's diameter.

- `symbols/small/<code>.svg` is used instead when a symbol is drawn fewer
  than `small_below` physical pixels across (rules text at 1×). The
  default's small versions have thicker line-drawn glyphs.
- Costs in the title bar get `cost_shadow`: the symbol's shape in `color`,
  offset by `offset` × its size.
- Symbols in rules text get `text_rim`: a band of `color`, `width` × the
  symbol's size, inside the shape's edge.

Leave out `cost_shadow` or `text_rim` to turn the effect off.

### Set symbol

```toml
[set_symbol]
symbol = "set-symbol/symbol.svg"
gem = "set-symbol/{rarity}.svg"

[set_symbol.rarity.mythic]
fill = ["#b2260e", "#f9b03a", "#ee8a26", "#b2260e"]
stops = [0, 0.45, 0.55, 1]
outline = "#0a0a0a"
```

The set symbol goes right-aligned on the type line, at the layout's
`set_symbol` box. The renderer uses the first of these that exists:

1. a card's own `set_symbol = "x.svg"`,
2. `symbol = "x.svg"` in `set.toml`,
3. the template's `set-symbol/symbol.svg`.

That SVG is drawn as a silhouette, filled with the rarity's `fill`
gradient (top left to bottom right, at `stops`, which are evenly spread
if you leave them out) inside an `outline`. If none of the three exists,
the rarity's gem `set-symbol/<rarity>.svg` (`common`, `uncommon`,
`rare`, `mythic`, `special`) is drawn as it is, scaled to the symbol's
height.

### Text styles

```toml
[text.title]
font = "fonts/Spectral-Bold.ttf"
weight = 700
color = "#111010"
# on_light = "#…"                                 # colour on light backgrounds
# shadow = { color = "#00000080", offset = [1, 2] } # canonical pixels
```

There is one style per text element:

- `title`, `type`, `pt`: the card name, the type line, and the power and
  toughness.
- `loyalty`: the numbers on the loyalty shield and badges.
- `rules`: rules text.
- `rules_italic`: reminder text and flavour text. Its font gives the
  italics; the colour is the rules text's.
- `collector`: the first collector line (number, set code, rarity).
- `artist`: the illustrator line.
- `prompt`: the art prompt shown on a card without art.

A style's fields:

- `font`: a TTF/OTF file in the template. It is italic if the font is.
- `weight`: picks the weight in a variable font (or the nearest face).
- `color`: the text colour.
- `on_light`: the colour on light backgrounds. This applies to the
  collector lines on white and silver borders and on light borderless
  frames, and to the prompt on light frames' art placeholders.
- `shadow`: drawn under the text.

Text sizes, and how far text may shrink to fit, are in the layout files.

## Layouts

`layouts/m15.toml` and `layouts/planeswalker.toml` hold every box, in
canonical pixels `[x, y, width, height]` on the 744 × 1039 card:

- `frame`: the frame inside the border.
- `title`, `type_line`: each has a `plate`, a `text` box, a `size` and a
  `min_size`.
- `cost`: the mana cost's right edge, centre line, symbol diameter, gap
  and shadow.
- `art`: `window`, and `borderless` (the window on borderless cards).
- `set_symbol`: its right edge, centre line, height and maximum width.
- `rules`: the `panel`, the `text` box, padding, size, `min_size`, line
  height, paragraph and flavour gaps, the loyalty indent, and `rows`
  (planeswalker rows).
- `pt`: the plate, the text box and the size.
- `loyalty` (planeswalkers): `badge_x`, `badge_size`, `badge_text` and
  the `shield` box.
- `collector`: its `box` and `size`.

Layouts must stay 744 × 1039. If you move a box, the layers placed on it
move with it. The layout overlay (⌥⌘⇧L, `docs/development.md`) outlines
the default layout's boxes.

## Making your own frame

1. Copy the default into your set (File ▸ Copy Default Card Template into
   Set), or start from `examples/sample-set/template/`.
2. Open `template/frames/r/frame.png` (1488 × 2078) in an image editor and
   paint over it. Keep the size. Areas under the art, the plates and the
   text box don't show on regular cards, but they do show on borderless
   cards and in other layouts, so fill them too. Save it, and every red
   card redraws.
3. For the plates and the text box, keep each part image's size (its box
   plus margins, at 2×). Keep the transparent margin where the shadow
   goes, and keep the pinline where `masks/pinline/<part>.png` says it is,
   or edit the mask too. Gold cards draw the colours' pinlines through
   that mask.
4. To change a colour everywhere, such as making every pinline in `r`
   orange, edit all of `frames/r/`. To change one thing for every
   colour, such as the art window's edge, edit `window.png` in each
   folder, or point the layer at one shared file (`file =
   "frames/window.png"`, with no `{frame}`).
5. If you want a different stack (a full-art frame, a textless frame, an
   extra overlay), write `[[layers]]` in your `template.toml`. Start from
   the default's list.

`card-render <set-dir> <out-dir> [card …]` draws cards with the set's
template without the app, and `--symbols sheet.png` draws every symbol.
`card-render bake-template <dir>` writes the default template again into
`<dir>`. It never overwrites the hand-written files that are already
there (`template.toml`, the layouts and the fonts), and it rewrites the
baked images and SVGs.

A set's copy of the template doesn't change when the app's default does.
A file you haven't touched stays the version it was copied as. To pick up
a newer default for some files, delete those files and run Copy Default
Card Template into Set again.

## How the default was made

`template-default/` is the frame the renderer used to draw procedurally,
drawn into files by `card-render bake-template`
(`crates/card_render/src/bake/`). The marble, plate grain and parchment
textures are computed at 2×, so 2× renders have real texture detail. The
procedural code lives only in the baker. The PNGs were then optimised with
`oxipng -o 4 --strip safe -r` (14 MB in all: frames about 11 MB, fonts
1.4 MB, symbols 0.5 MB). The default is built into the binary
(`include_dir!`) as the fallback.

## Licences

- **Frames, borders, masks, loyalty badges, rarity gems** (PNG/SVG in
  `frames/`, `borders/`, `masks/`, `loyalty/`, `set-symbol/`): our own
  work, generated by our code, under the project's Apache-2.0 licence. No
  Wizards of the Coast frame art is used.
- **Fonts** (`fonts/`): Spectral, Crimson Pro and Source Sans 3, all SIL
  Open Font License 1.1, with their licences beside them (`OFL-*.txt`).
- **Mana symbols** (`symbols/`): our coloured circles, with glyph outlines
  from the Mana font by Andrew Gioia (SIL OFL 1.1,
  `crates/card_render/assets/mana/LICENSE.md`). The mana symbols
  themselves are Wizards of the Coast's, used under the Fan Content
  Policy.

If you add your own files to a set's template, the licences are yours to
check. Don't copy frame PNGs from Card Conjurer or MSE packs into a set
you share: they carry Wizards of the Coast's frame art and have no
licence.
