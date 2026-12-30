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
  make `set.toml`, `card/` and `card art/` and copy the template into
  `template/`.
- **Existing sets**: Set ▸ Copy Default Card Template into Set copies the
  default into `template/`. Neither command ever overwrites a file that is
  already there, so you can also run it to get back a file you deleted.
- **A set without `template/`** uses the default as it is.
- **Live:** the app follows `template/` like every other file. If you save
  a frame, symbol, font, layout or `template.toml`, every card that uses it
  is drawn again (the render cache key includes a fingerprint of every
  file in `template/`). PNG and SVG files open in image tabs from the file
  tree.

`examples/sample-set/template/` holds only what the sample changes (a
per-card part); copy the default into a set to experiment on it.

## How a file is found

For every file a card needs, the renderer looks for
`<set>/template/<path>` first and then for `<path>` in the built-in
default; a card's own override in `template/cards/` comes before both
([Per-card overrides](#per-card-overrides)). A file that is there but doesn't load (a broken PNG, an SVG that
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
│   ├── planeswalker.toml  the tall planeswalker frame (four abilities, or long text)
│   ├── planeswalker_short.toml  the shorter one, more art (three abilities or fewer)
│   ├── token.toml         tokens; saga.toml, adventure.toml, split.toml,
│   └── …                  battle.toml, transform.toml, modal_dfc.toml, flip.toml,
│                          class.toml, leveler.toml, aftermath.toml,
│                          aftermath_turned.toml (see Layouts)
├── frames/<key>/          one folder per frame key, the parts of that frame:
│   ├── frame.png          the frame body: the whole card, 1488 × 2078
│   ├── window.png         the art window's edge: bevel, pinline, shadow
│   ├── title.png          the title plate
│   ├── type.png           the type line plate
│   ├── textbox.png        the rules text box
│   ├── pt.png             the power/toughness box
│   ├── crown.png          the legendary crown
│   ├── level-badge.png    a leveler's LEVEL badge, the P/T box pointed
│   ├── level-band.png     the shading of a leveler's level bands
│   ├── level-shade.png    the shading of each band's badge and P/T box
│   ├── mdfc-front.png     a modal double-faced card's mark (and mdfc-back.png)
│   ├── *-night.png        a double-faced card's back's plates and boxes
│   └── *-nyx.jpg, *-snow.*        frame effects (Frame effects; devoid's in colorless/)
├── borders/               black.png white.png silver.png: the border round the frame
├── masks/
│   ├── split.png          the two-color blend, left color → right color
│   ├── vertical.png       the same, top color → bottom color
│   └── pinline/<part>.png where each part's pinline is
├── symbols/               one SVG per mana symbol (w.svg, 2.svg, wu.svg, …)
│   ├── small/             bolder versions of the line-drawn ones, for small sizes
│   └── cost/              title-only symbols, with their own small/ versions
├── set-symbol/            common.svg uncommon.svg rare.svg mythic.svg special.svg
├── loyalty/               shield.png plus.png minus.png zero.png
├── faces/                 sun.png moon.png (marks by a transform card's
│                          name), chapter.png (a saga's
│                          badge), defense.png (a battle's shield), adventure.png
│                          (an adventure's page), hint.png (an MDFC's strip),
│                          level.png (a class's level bar), fuse.png (a fuse
│                          card's bar)
└── fonts/                 the TTFs and their licenses
```

**Frame keys** (`frames/<key>/`): `w u b r g` (the five colors), `gold`
(multicolor), `colorless`, `artifact`, `land`; `land_w land_u land_b
land_r land_g land_gold`, a land in a color (every part but the body,
which is `land`'s), and `neutral`, hybrid cards' plates. A card's key is
its frame: its `color` field if it has one, else `land` for lands, otherwise
the colors of its mana cost (see `Card::frame`). Borders: `black`,
`white`, `silver`. A `borderless` card has no border layer, and the frame
reaches to the card's edge.

## Per-card overrides

One card can have its own version of any part of the template: an image
in `<set>/template/cards/` named after the part and the card. The Island
in the sample set has its own blue mana symbol this way
(`template/cards/landsymbol-Island.png`); every other card keeps the
template's.

**Naming:** `<part>-<Card Name>[-N].<ext>`.

- `<part>` is one of the keywords below, in any case, followed by a
  separator: any dash (`-`, `–`, `—`, `−`, …, as for art versions), `_`,
  or a run of those with spaces (`textbox – Island.png`). A space alone
  is not a separator, so `Frame of Mind.png` is not a part file, and the
  frame of the card "Frame of Mind" is `frame-Frame of Mind.png`. The
  longest keyword that fits wins (`loyaltyplus-`, not `loyalty…`).
- `<Card Name>` matches the card's name as art file names do
  ([card-format.md](card-format.md#art-versions)): `_` is a space, only
  ASCII letters and spaces count, case is ignored. `landsymbol-island.png`,
  `LandSymbol_Island.png` and `landsymbol – ISLAND.png` all belong to
  Island.
- `-N` at the end (any dash, then digits) is the version; without it the
  file is version 1. `frame_Serra Angel-2.png` is version 2 of Serra
  Angel's frame.
- `<ext>`: PNG, JPEG, WebP, GIF, or SVG.
- `mana` takes the symbol's code (as in `symbols/<code>.svg`) and another
  separator before the name: `mana-u-Island.svg`, `mana-2-Sol Ring.png`,
  `mana-wu-Azorius Signet.svg`.

Only files directly in `template/cards/` count; any other file there is
left alone. The file tree's filter finds them by name (type `island`).

| keyword | replaces | placed on |
|---|---|---|
| `frame` | the frame body (whole card) | the `frame` layer's box |
| `border` | the border | the `border` layer's box |
| `window` | the art window's edge | the `window` layer's box |
| `crown` | the legendary crown | the `crown` layer's box |
| `title` | the title plate | the `title` layer's box |
| `type` | the type line plate | the `type` layer's box |
| `textbox` | the rules text box | the `textbox` layer's box |
| `pt` | the power/toughness plate | the `pt` layer's box |
| `shield` | a planeswalker's loyalty shield | the `shield` layer's box |
| `loyaltyplus`, `loyaltyminus`, `loyaltyzero` | the +N, −N and 0 loyalty badges | each badge |
| `setsymbol` | the set symbol | right-aligned in the set symbol's box, drawn as it is (no rarity colors) |
| `landsymbol` | the big emblem in a basic land's text box | three quarters of the text box's height, centered in it |
| `mana-<code>` | one mana symbol, wherever the card shows it (cost, rules text, a basic land's big symbol) | the symbol's square |

The layer keywords are the default template's layer names
(`[[layers]]`); a set whose `template.toml` names a layer differently
can't override that layer per card. A layer override is drawn as it is,
nine-sliced to the layer's box like the template's images (`slice`): it
replaces the whole composite, so on a gold, hybrid or land card it is not
split or tinted. Symbols and set symbols keep their shape inside their
box (a square for symbols).

**Resolution**, for each part of each card: the card's override (the
version it shows) → the set's template file → the built-in default. An
override that doesn't load is skipped with a warning, as a broken
template file is.

**Versions:** a card shows the lowest version of each part unless its
`[parts]` table names another:

```toml
[parts]
landsymbol = 2
mana-u = 3
```

A number with no file shows the lowest version. In the app, the card
tab's sidebar lists the card's overrides under "Card parts", one row per
part with a thumbnail of each version; a click shows that version
(writing `[parts]`, or removing the entry for the lowest version).
"+ Override part…" lists the parts the card draws that have no override
yet; a click copies the part as the card shows it now to
`template/cards/<part>-<Card Name>.<ext>` (the next version if there is
one) for you to edit. A frame layer is copied as the card's composite (two
colors blended, a land's tint) at the template's image size; symbols as
their SVG. A version's × (on hover, then "Move to Archive"), or the file
tree, deletes an override; a card showing it moves to the next version
([card-format.md](card-format.md#deleting-a-version)).

**Live:** override files are template files, so the template's
fingerprint, and with it every card's render cache key, follows them, and
`[parts]` is part of the card. Saving an override redraws the card.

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
version = 5
size = [1488, 2078]

[layouts]
regular = "layouts/m15.toml"
planeswalker = "layouts/planeswalker.toml"
planeswalker_short = "layouts/planeswalker_short.toml"
token = "layouts/token.toml"
saga = "layouts/saga.toml"
adventure = "layouts/adventure.toml"
split = "layouts/split.toml"
battle = "layouts/battle.toml"
transform = "layouts/transform.toml"
modal_dfc = "layouts/modal_dfc.toml"

[frames]
split_mask = "masks/split.png"
vertical_mask = "masks/vertical.png"
```

`version` is the manifest's format: 2 since the layouts of cards with more
faces, 3 since a leveler's band and badge layers, 4 since the printed M15
P/T box (no pinline, one color on a hybrid, a drop shadow in its margin)
and a leveler's `level_shade` layer, 5 since the frames as printed (the
`crown_border`, `back_pt_notch`, `indicator`, `stamp_notch` and `stamp`
layers).

**Old copies of the default.** A set's template starts as a copy of the
default, so when the default changes, the set still has the old files and
values. Each time a template loads, a file or TOML value that the default
has had at some point (in any version) counts as an old copy, not as the
set's own choice, so the current default's is used instead. Only what the
set really changed stays. The renderer knows every file and value the
default has had from `crates/card_render/stock/history.toml`, made from the
repository's history by `card-render stock-history . crates/card_render/stock/history.toml`
(run it after changing `template-default/`; a test fails if a default file
is missing from it). Images are known by their pixels, so a copy that was
saved again or optimized still counts. In `[[layers]]`, an entry the
default once had becomes the current default's layer of that name. If every
entry is the default's, the default's whole list is used, new layers
included. Files on disk aren't changed. A side effect: an image or value
that you set back to exactly what an older default had is treated as the
default's.

A set's template of an older version is also brought up to date when it
loads, since its `[[layers]]` replace the default's whole: from version 4
or older, the `crown_border`, `back_pt_notch`, `indicator`, `stamp_notch`
and `stamp` layers are added where the default has them (unless it has a
layer of that name); from version 3 or older the `level_shade` layer, from
version 1 or 2 the `level_band` and `level_badge` layers too, and from
version 1 the `adventure`, `hint` and `defense` layers, its `textbox` gets
`when = "text"` and its frame and border the default's slices. Its `pt`
and `level_badge` layers take the default's whole when they draw the
default's images (the set has no copy of `frames/<key>/pt.png` or
`level-badge.png`); a set with its own copies keeps its layers as they
are, so its images stay placed as they were made. The files on disk
aren't changed; a set's template without its own `frames/<key>/level-*.png`
uses the default's.

### Layers

`[[layers]]`, bottom to top: the frame is these images stacked. The default:

| name | file | box | when | what it is |
|---|---|---|---|---|
| frame | `frames/{frame}/frame.png` | whole card | always | the marble body (nine-sliced on a battle) |
| border | `borders/{border}.png` | whole card | bordered | the border, the frame's outline cut out of it (the layout's `frame_corners` and `frame_tab`) |
| art | (the card's art) | `art` | always | cover-fitted into the art window |
| window | `frames/{frame}/window.png` | `art` | bordered | the art window's edge: a near-black line round the art and the colored band round that |
| crown_border | `borders/crown-{border}.png` | `title` | legendary | the border above the crown's outline, where the crown dips to the plate |
| crown | `frames/{frame}/crown.png` | `title` | legendary | the legendary crown: the frame's stone in a scalloped band over the border above the title plate and down its sides, as printed |
| title | `frames/{frame}/title.png` | `title` | always | the title plate: flat, its ends rounded, lit along the top and shaded along the bottom, a near-black line and the colored band round it |
| type | `frames/{frame}/type.png` | `type` | always | the type line plate |
| textbox | `frames/{frame}/textbox.png` | `rules` | text | the rules text box |
| adventure | `frames/{frame}/adventure.png` | `adventure` | adventure | an adventure's page, its name's and type line's bars in the frame's night color (white text), as printed |
| hint | `frames/{frame}/hint.png` | `hint` | hint | an MDFC's pointed banner naming the other side (dark; the back's, light, from `[faces.night]`) |
| back_pt_notch | `frames/{frame}/back-pt-notch.png` | `back_pt_notch` | backpt | the text box's band jutting out beside the back's P/T on a double-faced front |
| indicator | `frames/{frame}/indicator.png` | `indicator` | indicator | a costless back's color indicator |
| level_band | `frames/{frame}/level-band.png` | `level_band` | leveler | the shading over each of a leveler's level bands |
| level_badge | `frames/{frame}/level-badge.png` | `level_badge` | leveler | a leveler's LEVEL badge on each level's band |
| level_shade | `frames/{frame}/level-shade.png` | `level_shade` | leveler | what each level's band does to its badge and P/T box, drawn only over them |
| pt | `frames/{frame}/pt.png` | `pt` | pt | the P/T box (on a leveler, one on each band) |
| stamp_notch | `borders/stamp-{border}.png` | `stamp` | rare | the border showing in the arch a holo stamp cuts into the text box |
| stamp | `frames/{frame}/stamp.png` | `stamp` | rare | the holo stamp: the band round its arch and a silver oval (our own foil) |
| shield | `loyalty/shield.png` | `shield` | loyalty | the starting loyalty's shield |
| defense | `faces/defense.png` | `defense` | defense | a battle's defense shield |

Text, mana symbols, the set symbol, loyalty badges and the collector line
are drawn on top of the layers.

Each layer has these fields:

- `file`: the image. `{frame}` stands for the card's frame key and
  `{border}` for its border.
- `art = true`: draw the card's art here instead of a file.
- `box`: the layout box the image is placed on. One of `card`, `art`
  (`art.window`, or `art.borderless` on borderless cards), `title`
  (`title.plate`), `type` (`type_line.plate`), `rules` (`rules.panel`),
  `pt` (`pt.plate`), `shield` (`loyalty.shield`, or over the P/T box),
  and on the layouts that have them `face_icon`, `hint` (`hint.plate`),
  `defense` and `adventure` (`adventure.page`), and on a leveler
  `level_band` (each level's band of the text box), `level_badge` (the
  `[leveler]` badge in each band) and `level_shade` (each band across
  the whole frame). If you leave it out, the image covers the whole card.
- `margin = [left, top, right, bottom]`: how far, in canonical pixels, the
  image reaches past the box, for shadows, bevels and the crown's arch.
- `slice = [left, top, right, bottom]`: the edges, in canonical pixels,
  that keep their size when the box isn't the image's shape (nine-slice).
  The middle stretches.
- `when`: `always` (the default), `bordered`, `borderless`, `legendary`,
  `pt` (power and toughness without a shield), `loyalty` (the shield for
  planeswalker loyalty or a [custom counter](card-types.md#custom-card-types)),
  `defense` (a battle's), `adventure` or `hint` (the layout has an
  adventure page or an MDFC hint strip), or `text` (the card has rules or
  flavor text, or its layout keeps the text box without it: every layout
  but a token's), or `leveler` (the layout has level bands: drawn once on
  each level's band, the `level_band` box's layer at 1/n, 2/n … n/n of
  its opacity for n levels, the `level_shade` box's the same way but
  only over that band's badge and P/T box), or `rare` (a rare or mythic
  card, on a layout with a `stamp` box).
- `pinline_mask`: an image the size of this layer's images whose alpha
  marks the pinline.
- `land_tint`: how strongly (0 to 1) a land's color shows over the land
  frame in this layer.
- `trim = true`: on a colored artifact, this layer is the artifact
  frame's, with the colors only in its pinline (the default's `frame`
  and `window`). Left out, the layers named `frame` and `window` are
  trim.
- `neutral = true`: a plate. On a hybrid it is `neutral`'s image, on a
  land of two colors `land`'s, with the colors in its pinline.
- `gold_split = true`: on a two-color gold card this layer is the two
  colors' own images blended, not gold's (the text box and the crown).
- `split_file`: the colors' images where a gold card's two are blended
  (`{frame}`), if the template has them, else `file`'s. The default's
  text box has `frames/<key>/textbox-split.png`: printed two-color gold
  halves are lighter than one color's text box (a hybrid's aren't) (measured on Niv-Mizzet, Parun, Lightning
  Helix, Rhythm of the Wild, Kolaghan's Command, Anguished Unmaking,
  Growth Spiral and Dovin's Veto: white `#f7f6f1`, blue `#e8eef8`, black
  `#eceae7`, red `#f4e2d8`, green `#e5eeec`).
- `one_color = true`: on a hybrid, this layer is drawn in the card's last
  color (the right one) alone, not blended; the default's `level_badge`
  and `level_shade` have it. (The P/T box is `neutral`: printed M15
  hybrids' are the neutral plate's silver, as on Kitchen Finks, Fireborn
  Knight, Alert Heedbonder, Ashenmoor Gouger and Blessed Ghoul.)

### Colors, lands and artifacts

How the layers' `{frame}` images combine depends on the card's colors
(its `color`, else its mana cost and type line;
[card-format.md](card-format.md)). They follow Magic Set Editor's M15
frames, so an imported set looks as it did there.

- **One color**: the frame key's images.
- **Gold** (two colors, not hybrid, or `multicolor` with colors):
  `gold`'s images, with the colors blended over them through the
  layer's `pinline_mask`: gold plates with bands that run from one
  color to the next, in the order cards print them (WU, UB, BR, RG, GW;
  WB, UR, BG, RW, GU). The `gold_split` layers (the text box and the
  crown) are the two colors' own, blended, as printed two-color gold
  cards have them. Three colors from the mana cost are plain gold; a
  `color` such as `white, blue, black, multicolor` gives three-color
  bands.
- **Hybrid** (every colored symbol is a hybrid of the two, or a `color`
  of colors without `multicolor`): every `{frame}` layer mixed from the
  colors' own, but the `neutral` layers (the title and type plates
  and the P/T box) are `neutral`'s with the colors in their bands, and
  the `one_color` ones (a leveler's badges) in the last color alone.
- **Colored artifacts** (`artifact, blue`): the `trim` layers (the
  frame and the art window) are `artifact`'s with the colors in their
  pinline, and the plates, text box and P/T box are the colors' (blended
  if several; gold with `multicolor`), as on Kaladesh-era and later
  colored artifacts.
- **Lands**: the land frame's body, and the rest in the color of mana
  the land makes: `land_<color>`'s images (the color's band, plates and
  P/T box, and a land's text box, more strongly tinted than a spell's, as
  printed lands have). A land of two colors blends theirs, with
  `land`'s plates and the colors in their bands; one of three colors
  or more, or that makes any color, is `land_gold`; one that makes only
  colorless mana is plain `land`. A land whose `color` names colors
  (`land, red, green, white`) blends theirs; with `multicolor` too it is
  plain `land` with the colors' bands. A template without
  `land_<color>` images tints `land`'s toward the color's at the
  layer's `land_tint`, with the color's pinline at full strength.
  A basic land's text box shows the color's emblem, large
  (`[symbols] land`).

**Blends.** Colors (up to five) blend:

- `horizontal` (the default): left to right. Two meet through
  `split_mask`; three, four and five make equal bands whose edges fade
  where MSE's do (three: 22–40% and 60–78% of the card's width).
- `vertical`: top to bottom, two through `vertical_mask`, more in the
  same bands down the card.
- `radial`: round the card clockwise from the top left, as MSE's radial
  hybrids: two side by side, a third along the bottom (from 55–77% of
  the height), four in the corners, five with a middle band.
- `overlay`: two colors laid over each other (MSE's symmetric overlay).
  With more it is `horizontal`.

`masks/split.png` is a whole-card alpha mask: transparent where the left
color shows and opaque where the right color does. The default fades
across the middle eighth (about 90 px, as printed two-color text boxes
and dual lands do). `masks/vertical.png` is the same from top to
bottom. A template without one of them blends across the middle fifth;
the bands of three colors or more and `radial` are drawn at MSE's places,
not from images.

### Frame effects

`[effects.<name>]` draws a card with a frame effect (its `frame_effect`,
or what its type line and rules text give: [card-format.md](card-format.md))
from other images: `files` maps a layer to the image it is drawn from on
such a card (after a layout's own and a back's), `opacity` a layer to how
see-through it is, and `full_art = true` puts the art under the frame:
softened over the whole card, then as it is in the window, with the frame
drawn over it. The default's:

```toml
[effects.nyx]
files = { frame = "frames/{frame}/frame-nyx.jpg" }

[effects.snow]
files = { frame = "frames/{frame}/frame-snow.jpg", title = "frames/{frame}/title-snow.png", type = "frames/{frame}/type-snow.png", textbox = "frames/{frame}/textbox-snow.png", pt = "frames/{frame}/pt-snow.png" }

[effects.devoid]
full_art = true
files = { frame = "", window = "frames/colorless/window-devoid.png", title = "frames/{frame}/title-devoid.png", type = "frames/colorless/type-devoid.png", textbox = "frames/colorless/textbox-devoid.png" }
```

An empty file leaves the layer out; a file with no `{frame}` is the same
for every frame (baked in the colorless frame's look).

- **Nyx**: the frame body a dark night sky in the color, with a print's
  coarse color grain, faint nebula clouds, thousands of pin-point stars
  (some cyan, magenta or yellow), a few hundred large ones with soft
  glows leaning to the color's light, and thin constellation lines
  between some of them (`bake/nyx.rs`). The sky's 10th, 30th and 60th
  percentile colors and the stars' brightness are measured beside the
  art on Ghostblade Eidolon, Bident of Thassa, Doomwake Giant, Anax and
  Noble Quarry; plates and text box as plain.
- **Snow**: frost drifting over the color's marble, about half the frame
  white; the plates, P/T box and text box near white, the color in their
  bands (Search for Glory, Avalanche Caller, Draugr Necromancer, Tundra
  Fumarole, Blizzard Brawl).
- **Devoid**: no frame body: the art shows through it unchanged. The
  bands round the plates, the art and the text box are cream (`#d3ccae`)
  whatever the color, the title plate is the color's and the type plate
  and text box light gray, the art showing through them all (their
  insides 62 % opaque; the bands and lines solid). Tuned on the real art of Eldrazi Displacer, Benthic
  Infiltrator, Complete Disregard, Crumble to Dust, Brood Monitor,
  Kozilek's Return and Thought-Knot Seer.

The frame bodies are JPEGs (they are opaque; a tenth of a PNG's size).

### The P/T box and level badge

The P/T box (`frames/<key>/pt.png`) and a leveler's badge
(`level-badge.png`) are one element on printed M15 cards, the badge only
pointed, and the default makes both the same way (`src/bake/m15box.rs`),
from an average of 16 printed boxes and badges (8 M15 levelers on
Scryfall, both level bands), each pixel over its face's color:

- **The box**: x 582.5–703.5, 54 tall (`[pt] plate = [582.5, 929, 121,
  54]` on a regular card; a leveler centers it in each band), straight
  top and bottom, its ends bowed out 1.5, the top corners nearly square
  and the bottom ones rounder. No pinline: gold cards have a gold box.
- **The badge**: x 44–141.5, 66 tall, centered in its band; square on the
  left, its point 0.48 of its height long (sides near 45°).
- **Light**: a flat face in the frame's P/T color inside a rim 1.05
  (top) to 1.17 (bottom) times as light (the badge's to 1.2); a soft
  shadow inside the face's top edge (6 wide, down to 0.4 of the face on
  the box, 0.35 on the badge's top) and inside its right edge or the
  point's upper side; the lower side of the point stays lit. A drop
  shadow falls below and a little left: the shape grown by 5, moved 4
  left and 7 down, blurred (σ 2.5) at 0.76 black; nothing above. The
  layer's margin (`[14, 4, 14, 22]`) holds it.
- **Color**: the face is the text box's color times the frame's
  measured ratio (median colors on the scans, P/T face over text box):
  white 0.966 0.932 0.893, blue 0.736 0.848 0.900, black 0.812 0.782
  0.784, red 0.969 0.881 0.845, green 0.893 0.909 0.905, gold 0.839
  0.759 0.527, artifact 0.896 0.910 0.922, land 1.015 0.970 1.014;
  colorless (no clean sample) neutral at the artifact's lightness.
- **The numbers**: the `pt` text style (Spectral Bold), as tall as
  printed (30 px for the digits) and centered as printed. The printed
  font's digits are about 20% wider.

### Leveler bands and badges

A leveler (a level up card, `leveler.toml`) is laid out as printed M15
levelers are (Caravan Escort, Kabira Vindicator, Knight of Cliffhaven,
Hada Spy Patrol, Coralhelm Commander, Hexdrinker, Kazandu Tuskcaller,
Beastbreaker of Bala Ged; all measured on Scryfall's scans):

- **Bands**: the text box (inside its edge x 55–689, y 654–955) in
  fixed bands, which on a two-level card meet at y 747.5 and 847.5
  (`[leveler] bands = [95, 100, 109]`); a card with one level or more
  than two shares the box in the same proportions. No lines between
  bands: each is a flat tint.
- **Text**: set as large as fits each band (printed levelers set little
  text larger: Caravan Escort's lines are 33 apart, Hada Spy Patrol's
  30), from 37 px down; below `fixed_min` (30) the bands that need more
  take it from the others instead. Lines 0.925 of the size apart (print
  is about 0.9; our rules font's ascenders and descenders are longer, so
  they would touch), 0.18 more between abilities. The card's own text
  starts at x 65, a level's at 152 (after its badge), and stops 8 before
  the P/T box. The same words end each line as on the printed cards.
- **Badge text**: `LEVEL` (14 px) and the range (`2-6`, 31 px) in the
  `pt` style, centered on x 82.5 with baselines 9.5 above and 19.5 below
  the band's middle, as printed.

Each level's band draws three frame layers, so they take the frame's
colors as the other parts do, by the rules above (gold's on a gold card,
a colored artifact's colors, a land's tinted at `land_tint`; on a
hybrid the band shading blended as the text box is, the badge and shade
in the last color as its P/T boxes are):

- `frames/<key>/level-band.png`: see-through color stretched over each
  level's band, at 1/n, 2/n … n/n of its opacity for n levels, so the
  first band (the card's own text) is the plain text box and the last is
  the darkest. On a two-level card the last band is the first band's
  color times the frame's ratio (the text box shades darker lower down
  by itself, so the image is made against the color where the last band
  is).
- `frames/<key>/level-badge.png`: the badge, in the P/T box's color.
- `frames/<key>/level-shade.png`: see-through color drawn over each
  band's badge and P/T box only, at 1/n … n/n of its opacity: on printed
  levelers they darken with their band.

**The darkest band**, over the text box:

| frame | band | P/T box and badge on it | how |
|---|---|---|---|
| white | 0.897 0.836 0.764 | 0.880 0.830 0.794 | measured (3 cards) |
| blue | 0.755 0.853 0.904 | 0.624 0.811 0.875 | measured (2) |
| green | 0.773 0.831 0.767 | 0.770 0.833 0.774 | measured (3) |
| black | 0.783 0.754 0.755 | as the band | derived |
| red | 0.930 0.720 0.613 | as the band | derived |
| gold, artifact, colorless, land | the P/T box's ratio at luminance 0.803 | as the band | derived |

The middle band of a printed two-level card is about half as dark (0.35
to 0.51 of the way), which 1/n … n/n draws.

Black and red levelers were printed only in Rise of the Eldrazi's old
frame. The same cards exist in both frames for white, blue and green, and
M15 kept each color's Rise of the Eldrazi darkness (darkest band
luminance 0.85, 0.83, 0.81 against 0.87, 0.83, 0.76) while moving its hue
as far as that color's P/T box moved between the frames; that predicts
M15 blue to 0.005 and green to 0.02 a channel. Black and red are made the
same way from their Rise of the Eldrazi bands (black 0.806 0.749 0.713,
red 0.926 0.725 0.601) and P/T boxes (0.813 0.756 0.719 and 0.976 0.899
0.842) and their M15 P/T boxes. Gold, artifact, colorless and land
have no leveler in any frame: they take the five's mean darkness
(luminance 0.803) in the hue of their own M15 P/T box, as black's band,
whose hue didn't move, has. On white and green the P/T boxes and badges
darken exactly as their band; blue's go darker (printed), the derived
frames' as their band.

A set's template overrides the images per frame key like any frame part
(`template/frames/r/level-badge.png`), and one card can have its own
(`template/cards/level_badge-<Card Name>.png`, see Per-card overrides).

### Loyalty

```toml
[loyalty]
plus = "loyalty/plus.png"     # +N abilities
minus = "loyalty/minus.png"   # −N
zero = "loyalty/zero.png"     # 0
badge_margin = [3, 10, 3, 10]
```

The badge images are placed on the layout's badge box (`badge_size`,
centered on `badge_x` and each ability's row) plus `badge_margin`. The cost
is drawn on the badge in the `loyalty` text style.

### Faces

```toml
[faces]
sun = "faces/sun.png"            # a transform card's front (and a battle's): a circled triangle
moon = "faces/moon.png"          # its back: the triangle pointing down
mdfc_front = "frames/{frame}/mdfc-front.png" # an MDFC's: a drop over the plate's end
mdfc_back = "frames/{frame}/mdfc-back.png"
chapter = "faces/chapter.png"    # a saga's chapter badge: a light hexagon
saga_spine = "faces/saga-spine.png" # the ribbon behind a saga's badges
level = "faces/level.png"        # a class's level bar: light, its top line dipping in the middle
fuse = "faces/fuse.png"          # a fuse card's bar
brush = "faces/brush.svg"        # before the artist's name
flavor_bar = "faces/flavor-bar.png" # between the rules and the flavor

# A double-faced card's back, as printed: these layers from their night
# images (plates and P/T box in the frame's darker color, the text box
# a little darker, the hint banner light), the title, type line and P/T
# in `text`; `layers` can draw any layer at a brightness (1 as it is).
[faces.night]
text = "#ffffff"
files = { title = "frames/{frame}/title-night.png", type = "frames/{frame}/type-night.png", pt = "frames/{frame}/pt-night.png", textbox = "frames/{frame}/textbox-night.png", hint = "frames/{frame}/hint-back.png" }
# A modal double-faced card's back: its text box lighter.
mdfc = { textbox = "frames/{frame}/textbox-mdfc.png" }
layers = {}
```

The marks are placed on the layout's `face_icon` box, left of the name
(a back's on `face_icon_back`, at the title's right end, where the
layout has one; an MDFC's mark is a drop pointing left over the plate's
end, rimmed in the band's color, then a white ring between thin dark
lines: the front's light with a dark triangle 27 × 23 px, the back's in
the frame's darker color with two white triangles, up then down, as on
Valakut Awakening and Zendikar Rising's MDFCs; `{frame}` in a mark's
file is the card's frame key, a one-color land's its color's). A
transform card's disc is 58 px across over the plate's left end, as
printed (Delver of Secrets, INR). The
night colors are measured on Innistrad Remastered's and March of the
Machine's backs. A modal double-faced card's back has its own lighter
text box (`[faces.night] mdfc`, over `files`): measured on Kaldheim's
gods' backs (white `#e9e0dd`, blue `#d4ddf0`, black `#cac5c6`, red
`#e2c3be`, green `#c8cdcd`, gold `#eee5d7`) and, for a land back, on
Zendikar Rising's (white `#dcd4d6`, blue `#c1cbe4`, black `#bab6bd`, red
`#d8c0bd`, green `#b8c0bf`). A chapter badge is
placed on the saga layout's badge size, centered on `badge_x` and its
row, with the numeral in the `type` text style (a `I, II —` line gets
two badges), on the spine, nine-sliced from the first chapter down to
the text box's bottom; the chapters are ruled apart with the flavor
bar, as printed. A level bar is nine-sliced to the class layout's bar
(`[class] bar` tall, the text panel's width), with the level's cost and
a colon at the left in the rules text and `Level 2` at the right in the
`type` text style, as printed. A fuse
card's bar is nine-sliced to `split.toml`'s `[halves.fuse]` plate, with
"Fuse" at its start in the `type` text style.
A leveler's badges and band shading are frame layers, in the frame's
colors ([Leveler bands and badges](#leveler-bands-and-badges)). How cards get these layouts: [card-format.md, "Layouts and
faces"](card-format.md#layouts-and-faces).

### Mana symbols

```toml
[symbols]
dir = "symbols"
small_below = 42
land = "symbols/land/{color}.svg"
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
- In the title bar, `symbols/cost/<code>.svg` and
  `symbols/cost/small/<code>.svg` can replace those symbols. The default
  enlarges the numbers and five color emblems inside the same circles.
  A set's own symbol still takes precedence over a built-in cost, so
  you only need a cost file to use different artwork in the title.
- Costs in the title bar get `cost_shadow`: the symbol's shape in `color`,
  offset by `offset` × its size.
- Symbols in rules text get `text_rim`: a band of `color`, `width` × the
  symbol's size, inside the shape's edge.

Leave out `cost_shadow` or `text_rim` to turn the effect off.

A basic land's text box shows `land` with `{color}` its color's letter
(`symbols/land/u.svg`): the default's are the color's emblem alone, in
the color, with a soft shadow, as printed basics have, drawn three
quarters of the text box's height.

### Set symbol

Open **Set symbol overview** inside `template/set-symbol/`, alongside
the SVGs, or from the `set.toml` Preview even before that folder exists.
The folder's **+** opens it too. Preview a design enlarged and at card size in
common, uncommon, rare, mythic and special. One shape gets all five
colors from the template.

**Size on cards** adjusts the active symbol immediately. Use **−** and
**+** in 5% steps from 50% to 115%, or choose **75%**, **85%** or **100%**.
The size is relative to each layout's symbol box, including its maximum
width. Resizing or replacing a symbol keeps the visible artwork centered
on the original symbol at 100%, ignoring transparent margins. Wide
replacements shrink to fit the type plate rather than slipping sideways.

The live type line shows a card from the set on the regular layout,
or an example if there isn't a suitable card. **Show original** overlays
the original in blue for comparison; the overlay never prints. Use the
**Position** arrows for small adjustments. X increases to the right,
Y down. The controls stop at the edge of the frame. **Reset position**
recenters the symbol without changing its size or design. When you
select another design, size and position changes affect only the preview
until you choose **Use on cards**.

**100%** restores the size without changing the design. **Reset set symbol**
restores the original size, position and design: the downloaded or imported
symbol in `template/set-symbol/symbol.svg`, or the default rarity diamond
for a new set. Saved designs and individual card overrides stay untouched.
For a read-only Magic set, these display choices are local to this computer
and never change the downloaded files.

Under **Commands**:

- **Model** shows the generator and model that **Generate symbol** will
  use. Pick a model from a connected provider or choose **Custom…** and
  enter its model ID. This choice is remembered on this computer for set
  symbols only; it doesn't change chat or regular card art. **Use art
  default** follows the current [art settings](art.md#backends) again.
  For Codex, the name is the model calling its image tool; the tool
  doesn't report its internal image model. A missing provider won't
  silently switch to another account. History credits the model used
  when the request started.
- Describe the mark, then **Generate symbol** asks the
  [art backend](art.md) for one black silhouette on white. The app
  traces it into an SVG with transparent cutouts. **New geometric design**
  makes a variation locally, without an AI account.
- **Get Magic symbol** uses the set code to fetch its icon from Scryfall.
  [Downloaded Magic sets](magic-sets.md#adding-one) get theirs automatically.
- **Import symbol…** accepts an SVG, a Magic Set Editor symbol or set
  ([MSE](mse.md#the-set-symbol)), or a dark design on white or transparent
  in PNG, JPEG or WebP. Importing a set here reads only its symbol.

New designs go to separate SVG files in `template/set-symbol/`.
Select one under **Saved designs**, then **Use on cards**. This changes
the set's `symbol` override without replacing the other files. Selecting
the original `symbol.svg` removes the override. Cards with their own
symbol keep it.

```toml
[set_symbol]
symbol = "set-symbol/symbol.svg"
gem = "set-symbol/{rarity}.svg"

[set_symbol.rarity.mythic]
fill = ["#b2260e", "#f9b03a", "#ee8a26", "#b2260e"]
stops = [0, 0.45, 0.55, 1]
outline = "#0a0a0a"
```

The original symbol sits at the right of the type line in the layout's
`set_symbol` box. Its center anchors other designs. A set keeps its symbol in its template, as
`template/set-symbol/symbol.svg` beside the rarity gems; nothing of it
goes in the set's own folder. The renderer uses the first of these that
exists:

1. a card's own `set_symbol = "x.svg"`,
2. `symbol = "x.svg"` in `set.toml` (an explicit override, such as
   `symbol = "symbols/alt.svg"`; older sets had their symbol here),
3. the template's `set-symbol/symbol.svg`.

A set from before, whose `set.toml` says `symbol = "symbol.svg"` for an
SVG in the set's folder, has it moved to `template/set-symbol/symbol.svg`
and the line taken out when the app opens it, in one history commit
(`card::set_symbol`). If the template had a different `symbol.svg`, that
one goes to the archive (the set's was what the cards showed); an
identical one stays and the set's copy goes to the archive. A `symbol`
naming a file in a subfolder stays as it is.

Opening `template/set-symbol/symbol.svg` (or another SVG there that isn't
a rarity gem, such as `symbol (imported).svg`) shows its Preview: the
symbol in each of the five rarities as cards draw it, large and at about
card size, and whether cards show it. Card images follow the file: the
template's files, this one too, are part of each card's cache key.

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
# on_light = "#…"                                 # color on light backgrounds
# shadow = { color = "#00000080", offset = [1, 2] } # canonical pixels
# tracking = -0.01                                 # extra space after each letter, in ems
```

There is one style per text element:

- `title`, `type`, `pt`: the card name, the type line, and the power and
  toughness.
- `loyalty`: the numbers on the loyalty shield and badges.
- `rules`: rules text.
- `rules_italic`: reminder text and flavor text. Its font gives the
  italics; the color is the rules text's.
- `collector`: the collector line as printed: the rarity's letter and
  the number (`U 0740`, four digits) above the set code and language
  (`FDN • EN`, the set's `language`, else EN; in another language its
  dictionary's `language_code`, `SV`: [languages.md](languages.md)), set
  wide. The fixed words the renderer writes in another language (a
  leveler's `NIVÅ`, the fuse bar's word) come from the language's
  dictionary, not the template.
- `artist`: the artist's name, after the brush (`[faces] brush`), in
  small caps.
- `legal`: the set's `copyright` line at the right of the collector line
  (none without it; [set-format.md](set-format.md)).
- `prompt`: the art prompt shown on a card without art.
- `back_pt`: the back face's P/T on a double-faced card's front, gray as
  printed.

A style's fields:

- `font`: a TTF/OTF file in the template. It is italic if the font is.
- `weight`: picks the weight in a variable font (or the nearest face).
- `color`: the text color.
- `tracking`: extra space after each letter, in ems (negative sets it
  tighter): the default's rules text is tracked in a little to match
  print's widths.
- `on_light`: the color on light backgrounds. This applies to the
  collector lines on white and silver borders and on light borderless
  frames, and to the prompt on light frames' art placeholders.
- `shadow`: drawn under the text.

Text sizes, and how far text may shrink to fit, are in the layout files.

## Layouts

`layouts/m15.toml` and `layouts/planeswalker.toml` hold every box, in
canonical pixels `[x, y, width, height]` on the 744 × 1039 card; the other
layouts are the same with what their kind changes. A card's layout
(`card::Card::card_layout`) picks the file:

| file | for | what's different |
| --- | --- | --- |
| `token.toml` | tokens | full-art (`art.window` is the frame; its own border, no art window edge), a full-width title plate with the name centered in small caps (`title.center`, `title.small_caps`: the `title_sc` text style, `on_dark` on a black token's dark plate, `frames/{frame}/title-token.png`), its rules centered (`rules.center`) on a see-through text box (`frames/{frame}/textbox-glass.png`); `[textless]` moves the type line down for a token with no text (the text box layer, `when = "text"`, is left out, unless `[textless] panel` gives the empty strip of text box printed tokens keep under the type line, the P/T box on it, as on Foundations Jumpstart's Soldier) |
| `saga.toml` | sagas | the art on the right half, the text box on the left with one row per paragraph, the type line at the bottom; `[saga]` places the chapter badges (`badge_x`, `badge_size`, `badge_text`, and `badge_gap` between a `I, II —` line's two); the reminder text runs over the badges' column (`rules.lead_indent`) with room round it (`rules.lead_pad`), and the chapters' rows end well above the box's bottom, so the lines break and the rows fall where History of Benalia's do |
| `adventure.toml` | adventurers | the creature's text on the right half; `[adventure]` has the `page` and the adventure's own `title`, `cost`, `type_line` and `rules` (smaller and tighter than the creature's, 34 px at 0.9, so Stomp's and Swift End's lines break as printed) |
| `split.toml` | each half of a split card | **516 × 744**: a narrow M15 card at the printed half's size, its own border (`borders/split/`), its frame and tab put 1:1 at `[halves] first` and `second` on the sideways card (1039 × 744); the card has one border and one collector line (`[halves] collector`, a box on the card turned upright: along its bottom), and a fuse card a bar along the long side (`[halves.fuse]`: `plate`, `text`, `size`, `min_size`), the halves ending above it with a shorter art window |
| `aftermath.toml` | an aftermath's first half | **744 × 639**: a whole card's top, its frame put on the card 1:1 at `[halves] first`; `[halves]` also places the second half and the collector line |
| `aftermath_turned.toml` | an aftermath's second half | **448 × 779**: a narrow card as read with the card turned counter-clockwise, its frame turned a quarter to the right onto `[halves] second` (`turned = true`), as printed |
| `flip.toml` | flip cards | the name, text box and type line (with the P/T at its right end) at the top, the art in the middle centered on the frame's middle; the second face is drawn on the same layout and turned upside down over the bottom, from the art window's bottom to the frame's |
| `class.toml` | classes | the art on the left, the text on the right; `[class]` (`bar`, `cost_diameter`, `text`, `gap`) sizes the level bars, one per `{2}{G}: Level 2` line |
| `leveler.toml` | level up cards | the M15 regular layout with its text box in bands, as printed ([Leveler bands and badges](#leveler-bands-and-badges)); `[leveler]` places the badge (`badge_x`, `badge_size`), `LEVEL` and the range on it (`badge_label` and `badge_text` sizes, centered on `badge_text_x`, baselines `label_baseline` and `text_baseline` from the band's middle), where a level's text starts (`text_x`), the space before each band's P/T box (`pt_gap`), the bands of a two-level card (`bands`) and the smallest text they keep those proportions for (`fixed_min`). The `pt` layer is drawn on each band at the `[pt]` plate's x and size, not in the corner |
| `battle.toml` | a battle's front | **1039 × 744**, landscape, turned sideways on the printed card: the art fills the frame (`art.window` is the frame), its own border with a wide left side (`borders/battle/`, no art window edge), `defense` the spiked shield's box at the bottom right corner, `face_icon` the front's mark, `back_pt` the back's P/T, and the collector line `upright` |
| `transform.toml` | transform sides | `face_icon`, the mark's box, and the title moved right of it |
| `modal_dfc.toml` | MDFC sides | `face_icon`, and `[hint]` (`plate`, `text`, `size`): the strip at the bottom of the text box |

`planeswalker.toml` is as printed (Jace, the Mind Sculptor 2XM): the art
runs down behind the abilities, which sit on a see-through text box
(`frames/{frame}/textbox-glass.png`) standing on the border, and the
starting loyalty's shield is tucked into the bottom right corner.

### Short and tall planeswalker frames

Print has two planeswalker frames, and so does the template:
`planeswalker.toml`, the tall one, and `planeswalker_short.toml`, the
shorter one printed on planeswalkers with three abilities or fewer. The
short frame's type line and ability box sit where a regular M15 card's
do (the type plate at y 586, 72 px lower than the tall frame's 514), so
72 px more of the art shows above them; the ability box ends where the
tall one's does, and the cost badges, the loyalty shield, the see-through
box (`frames/{frame}/textbox-glass-short.png`, its border
`borders/planeswalker_short/`) and the art running behind it are the
tall frame's.

Every card drawn in a planeswalker frame (a Planeswalker, a card type
with `layout = "planeswalker"`, or a card with `layout = "planeswalker"`)
gets the short frame when

- it has at most three loyalty abilities (lines starting with a cost),
  and
- its rules and flavor text fit the short frame's box at the short
  layout's `rules.min_size` (24 px; the tall frame goes down to 14) or
  larger, in English and in every language the card has a translation
  for, so the frame doesn't change with the language drawn.

Otherwise it gets the tall frame: Jace, the Mind Sculptor (four
abilities) stays tall, Tezzeret the Seeker (three) is short. Raise or
lower `[rules] min_size` in a set's `layouts/planeswalker_short.toml` to
use the short frame for less or more text, or set `planeswalker_short =
"layouts/planeswalker.toml"` under `[layouts]` in `template.toml` to draw
every planeswalker tall.

A double-faced card's planeswalker side uses a planeswalker frame too, and a
battle's back and both sides of a meld card `transform.toml` (a meld
card's back is the melded card drawn twice the size, this card's half of
it turned sideways). Boxes in every layout:

- `frame`: the frame inside the border; `frame_radius` its corners, or
  `frame_corners` [top left, top right, bottom right, bottom left]; and
  `frame_tab`, a box joined to it below: the text box standing on the
  border where the frame's bottom corners curve in, as printed. The
  baker cuts this outline out of the layout's border; the card's art
  never shows outside it.
- `layer_files`: the layout's own images for template layers, by layer
  name (`{ border = "borders/battle/{border}.png", window = "" }`; an
  empty file leaves the layer out on this layout).
- `face_icon_back`: the back's mark at the title plate's right end (the
  back's name then starts where a regular card's does); `indicator`: a
  costless back's color indicator (its type line starts after it);
  `back_pt_notch`: the notch in the text box's band beside `back_pt`.
- `stamp`: where a rare's or mythic's holo stamp goes (the bottom
  middle of the text box).
- `back_pt` (double-faced fronts): `text` and `size`; the back's P/T,
  right-aligned, in the `back_pt` text style.
- `title`, `type_line`: each has a `plate`, a `text` box, a `size` and a
  `min_size` (and `center`, `small_caps`).
- `cost`: the mana cost's right edge, center line, symbol diameter, gap
  and shadow.
- `art`: `window`, and `borderless` (the window on borderless cards).
- `set_symbol`: its right edge, center line, height and maximum width.
- `rules`: the `panel`, the `text` box, padding, size, `min_size`, line
  height, paragraph and flavor gaps, the loyalty indent, and `rows`
  (planeswalker rows).
- `pt`: the plate, the text box and the size.
- `loyalty` (planeswalkers): `badge_x`, `badge_size`, `badge_text` and
  the `shield` box.
- `collector`: its `box` and `size`; `upright = true` on a landscape
  layout puts the box on the card turned upright.

Layouts must stay 744 × 1039 (the battle's 1039 × 744, a split half's
516 × 744, the aftermath halves' 744 × 639 and 448 × 779); a file of
another size is warned about and the default used. If you move a box, the layers placed on it
move with it. The layout overlay (⌥⌘⇧L, `docs/development.md`) outlines
the boxes of the card's layout in the set's template.

## Making your own frame

1. Copy the default into your set (Set ▸ Copy Default Card Template into
   Set).
2. Open `template/frames/r/frame.png` (1488 × 2078) in an image editor and
   paint over it. Keep the size. Areas under the art, the plates and the
   text box don't show on regular cards, but they do show on borderless
   cards and in other layouts, so fill them too. Save it, and every red
   card redraws.
3. For the plates and the text box, keep each part image's size (its box
   plus margins, at 2×). Keep the transparent margin where the shadow
   goes, and keep the pinline where `masks/pinline/<part>.png` says it is,
   or edit the mask too. Gold cards draw the colors' pinlines through
   that mask.
4. To change a color everywhere, such as making every pinline in `r`
   orange, edit all of `frames/r/`. To change one thing for every
   color, such as the art window's edge, edit `window.png` in each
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
(`crates/card_render/src/bake/`). The procedural code lives only in the
baker. The PNGs were then optimized with `oxipng -o 4 --strip safe -r`
(27 MB in all, most of it the textured `frame.png` of each color). The
default is built into the binary (`include_dir!`) as the fallback.

### The default's colors

The colors are measured on Scryfall's scans of printed M15 cards
(`bake/look.rs`): six commons per color from Core 2019, Dominaria, Core
2020, Throne of Eldraine, Kaladesh and Zendikar Rising, the median of
each part: the frame body at its 10th, 50th and 90th percentile of
lightness, the band round the plates, art and text box, the plates and
the text box. Gold's band, plates and text box are a three-color
card's (Korvold), the land's a colorless land's (Reliquary Tower);
lands in a color are measured on the Dominaria United basics and dual
lands, hybrids' neutral plates (and P/T box) on Fireborn Knight and
Kitchen Finks. Some were moved since toward the audit's current
printings: blue's body is cyan as on Counterspell (FDC) and Delver of
Secrets (INR), white's a little darker and yellower (Serra Angel, FDN),
the artifact's bluer (Sol Ring, TRC), black's plates darker (Dark
Ritual, MSC) and gold's plates less saturated (Niv-Mizzet, OTC).

The shapes are measured the same way: the frame starts 30 px in, its
bottom corners curve in (58 px) to the text box, which stands on the
border with its band; every plate, the art and the text box have a 2 px
near-black line and a 6 px band of the color round them; the crown is
traced from three printed legends.

The frame body is a procedural marble (mottling and veins, our own)
graded through its three colors, so it is as dark, light and contrasty
as print's (each color's grain is its own size: red's fine, blue's
broad). The artifact frame is grainy metal with long diagonal scratches
instead, and black's clouded dark stone set with glossy beads, as
printed (Sol Ring, Dark Ritual). Plates and the text box are flat, as printed, with a fainter
grain of their own color.

## Licenses

- **Frames, borders, masks, loyalty badges, rarity gems** (PNG/SVG in
  `frames/`, `borders/`, `masks/`, `loyalty/`, `set-symbol/`): our own
  work, generated by our code, under the project's Apache-2.0 license. No
  Wizards of the Coast frame art is used.
- **Fonts** (`fonts/`): Spectral (and Spectral SC), Petrona and Source Sans 3, all SIL
  Open Font License 1.1, with their licenses beside them (`OFL-*.txt`).
- **Mana symbols** (`symbols/`): our colored circles, with glyph outlines
  from the Mana font by Andrew Gioia (SIL OFL 1.1,
  `crates/card_render/assets/mana/LICENSE.md`). The mana symbols
  themselves are Wizards of the Coast's, used under the Fan Content
  Policy.

If you add your own files to a set's template, the licenses are yours to
check. Don't copy frame PNGs from Card Conjurer or MSE packs into a set
you share: they carry Wizards of the Coast's frame art and have no
license.
