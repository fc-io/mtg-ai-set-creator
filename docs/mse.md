# Magic Set Editor

[Magic Set Editor](https://magicseteditor.boards.net) (MSE) keeps a set
in one `.mse-set` file. The app imports one into a set folder and exports
a set as one, from the File menu or the command line. The code is the
`mse` crate (`crates/mse`, no GPUI), tested with real files saved by MSE
(`crates/mse/tests/fixtures/README.md`). Step-by-step how-to:
[mse-guide.md](mse-guide.md).

## In the app

**File ▸ Import ▸ Magic Set Editor Set (.mse-set)…** asks for the file,
then shows what's in it (the set's title, how many cards) and asks:

- **Import into**: **A new set…** (asks where, the folder named after the
  MSE set; the set gets the default card template, lore folder and art
  styles, as New Set… makes) or **This set**;
- into this set, **Same name**: what to do with a card whose name the set
  has already (the dialog says how many there are): **Skip** it (the set's
  card stays), **Rename** it ("Rajang (imported)", its faces too), or
  **Overwrite** the set's card file (its images become new art versions);
  cards of one name inside the MSE set are always renamed;
- **Art**: copy the card images into `card art/`.

Then the report: "Imported 90 cards and 88 images (3 warnings)", what was
skipped, renamed or overwritten, every warning (lossy conversions, fields
not used), and the MSE fields kept in the cards' `[mse]` tables, with
**Open the Set** for a new set. The status bar repeats the summary.

**File ▸ Export ▸ Magic Set Editor Set (.mse-set)…** asks for the
**Stylesheet** (MSE's frame for the set: `m15` unless the set came from
MSE, then the one it had; `m15-altered`, … from the menu) and whether to
include each card's **Art**, then where to save (`export/<Set>.mse-set`
by default), and shows how many cards and images went out and anything
MSE can't show. Both are in the command palette too ("File: Import Magic
Set Editor Set", "File: Export …").

## On the command line

```bash
mtg-ai-set-creator import-mse <file.mse-set> <set-dir> [--conflict skip|rename|overwrite] [--no-art]
mtg-ai-set-creator export-mse <set-dir> <file.mse-set> [--stylesheet NAME] [--no-art]
```

[cli.md](cli.md#import-mse-and-export-mse).

## The file

A `.mse-set` is a zip: a `set` file and the files it names, card images
`image1`, `image2`, … (no extension; MSE reads PNG and JPEG), the set
symbol (`symbol1.mse-symbol`, [below](#the-set-symbol)). MSE can also save it as a folder of those
files; import reads either. Export deflates the `set` file and the symbol
and stores the images as they are (deflate can't shrink a JPEG or PNG,
and took most of the export's time). The `set` file is MSE's indented text format
(`mse::tree`): `key: value` lines, one tab per level, a key with nothing
after its colon followed by its block (`card:`) or a multi-line value
(`rule_text:`). Keys are compared with spaces as underscores, so MSE
0.3's `casting cost` is `casting_cost`; MSE 0.3's `include file:` card
files are read in. Export writes as MSE 2 does: a byte order mark,
`mse_version: 2.0.2`, `game: magic`, then `stylesheet`, `set_info`, one
`card:` block per card, the custom keywords, `version_control`.

## How fields map

| MSE | Card file | Notes |
| --- | --- | --- |
| `name` | `name` | Tags stripped. A card with no name isn't imported (counted in the report). |
| `casting_cost` | `mana_cost` | `2WU` ↔ `{2}{W}{U}`; hybrid `W/U` ↔ `{W/U}`, `2/W` ↔ `{2/W}`; Phyrexian `H/W` ↔ `{W/P}`, `H/W/U` ↔ `{W/U/P}`; `C`, `S`, `X`, `T`, `Q` as they are; digits are one number (`10`), except before a `/` (`22/W` is `{2}{2/W}`). |
| `super_type`, `sub_type` | `type_line` | `Legendary Creature — Human Wizard`. Export tags the super type `<word-list-type>` as MSE does. |
| `rarity` | `rarity` | common, uncommon, rare, `mythic rare` ↔ `mythic`, special. MSE's `basic land` is common here and `masterpiece` special (a warning; the MSE rarity is kept and goes back out). A rarity of ours MSE lacks is exported as the nearest (a warning). |
| `rule_text` | `rules_text` | `<i>` stays `<i>` (the card format's [italics](card-format.md#italics)), both ways; other tags dropped, text kept: `<kw-a>` keywords, `<atom-cardname>` (the card's name, as text), reminder text, spell-check and separator tags; `<sym>`/`<sym-auto>` symbols become braces (`<sym-auto>2R</sym-auto>` → `{2}{R}`), but only symbols: MSE sometimes saves `<sym>` the wrong way round (`cost </sym>0<sym>. Then mint`), so a `<sym>` ends at the first character that isn't a symbol, at a word or at another tag, the rest kept as text, and a stray `</sym>` is ignored; MSE's `\x01` is `<`. Export puts symbols in `<sym>`, italics in `<i>` and the card's name, `CARDNAME` and `~` in `<atom-cardname>`; MSE finds keywords itself. Lines stay lines. |
| `flavor_text` | `flavor_text` | Without its `<i-flavor>` (an empty one is no flavor text); export wraps it again. |
| `power`, `toughness` | `power`, `toughness` | |
| `loyalty` | `loyalty`, or a battle's `defense` | MSE's battle frame shows defense in `loyalty`. |
| `loyalty_cost_1` … | the planeswalker's rules lines | `+2` in front of line 1 (`+2: …`); export takes each line's cost out into `loyalty_cost_N` (stylesheet `m15-planeswalker`). |
| `illustrator` | `artist` | A face's own only when it differs. |
| `custom_card_number` | `collector_number` | MSE's own `card_number` is worked out by MSE and not saved. |
| `card_color` | `color` | MSE's words are the card format's: `blue, red` (hybrid), `blue, red, multicolor` (gold with blue-to-red pinlines), `vertical`, `radial`, `overlay`, three to five colors, `land, green`, `artifact, blue` (a colored artifact), …, so Rajang's back (`blue, red, multicolor, horizontal`) has the blue/red gold frame here. MSE writes colors in its own order (white, blue, black, red, green) and draws them as cards print them (green before white; `reversed` turns them round); `color` has them in the order drawn (`white, green, hybrid` comes in as `green, white`, and goes out with `reversed` if written `white, green`). Colors in an order MSE can't draw (three or more, neither as printed nor reversed) go out as printed, with a warning. Only when it isn't what the face's mana cost and type line give. MSE's words, when they differ from ours, are kept in `[mse]` and go back out while the face still shows that frame. |
| `border_color` | `border` | White and silver; MSE has no borderless (exported black, with a warning). |
| `image`, `image_2` | `card art/` | The image named after the card (or face) by the art-matching rules ([card-format.md](card-format.md#art-versions)), in its real format (`rajang.png`). A name taken already, or Overwrite, makes the next version and sets `art`. Export writes the art each card shows. |
| `set_info`: `title`, `set_code`, `description`, `copyright` | `set.toml`: `name`, `code`, `description`, `copyright` | Only for a new set; importing into a set leaves its `set.toml` alone (but for keywords, below). No title: the file's name. No code: one made from the name. |
| `keyword` blocks: `keyword`, `match`, `reminder`, `rules`, `mode` | a file per keyword in `keywords/`: `name`, `pattern`, `reminder`, `rules` ([keywords.md](keywords.md)) | `match`'s parameters by type: `Pack <atom-param>number</atom-param>` ↔ `Pack {N}`, `mana` ↔ `{mana}`, `cost` ↔ `{cost}`, others `{text}` (MSE's `name` on export). The reminder script is translated both ways ([Keywords](#keywords), below); script beyond that is kept as written with `auto_reminder = false` (a warning), MSE's own `match` and `reminder` in the file's `[mse]` table so they go back out unchanged. Importing into a set writes the keywords it doesn't have (by name; the report lists them). The reminder MSE wrote after such a keyword on a card (`<i-auto>(…)</i-auto>`) is dropped when the keyword ends its line, since the app draws it; MSE adds it again itself. Where MSE merged several keywords' reminders into one parenthesis (`Toxic 2, Pack 1 (Players dealt … two poison counters. When you cast this creature, …)`), its reminder atoms (`<atom-reminder-*>` in each `<kw-…>`) split it per keyword: the part for a keyword the app draws is dropped, the others stay, each in its own parentheses (`Toxic 2, Pack 1 (Players dealt … two poison counters.)`, Pack's drawn after it). |

### Keywords

An MSE keyword's reminder is a script in MSE's own language: text with
`{…}` expressions in it. The ones real keyword packs use are translated
into reminder text templates ([keywords.md](keywords.md#reminder-text))
on import and written back on export:

| MSE | Here | Pack 1 / Pack 2 |
| --- | --- | --- |
| `{param1}` | `{N}` | 1 / 2 |
| `{english_number(param1)}` | `{N:words}` | one / two |
| `{english_number_a(param1)}` | `{N:a}` | a / two |
| `{english_number_multiple(param1)}` | `{N:multiple}` | (nothing) / two |
| `{english_number_ordinal(param1)}` | `{N:ordinal}` | first / second |
| `{to_title(english_number(param1))}` | `{N:Words}` | One / Two |
| `counter(s)` after a number (MSE's plural hint) | `counter{N:s}` | counter / counters |
| `<singular>mouse</singular><plural>mice</plural>` | `{N:mouse\|mice}` | mouse / mice |
| `{if param1.value == "1" then "x" else "y"}` (or `!= 1`, no else) | `{N:x\|y}` | x / y |
| `{for_mana_costs(add:"pay ", param1)}` | `{cost:+pay }` | pay {2}{G} / discard a card |
| `{this_or_that("creature", upper:true)}` | `{This:creature\|that}` | This creature (That on anything else) |
| `{this_or_that("type")}`, other kinds | `{this:type}`, `{this:artifact}` | this land, this spell |
| `{to_lower(param1)}` | `{text:lower}` | |
| `a {param1}` (MSE makes it "an" before a vowel) | the same | an Elf |

MSE's `this_or_that("creature")` says "that creature" on every card
that isn't a creature (a land too), so it comes in as
`{this:creature|that}`, which writes the same; the app's own
`{this:creature}` names another permanent by its type ("this land") and
goes out as a script that does the same (`{if is_creaturish(card.type) or
is_spell(card.type) or contains(card.type, match:"Aura") or …
then this_or_that("creature") else this_or_that("type")}`), read back
as `{this:creature}`.

Which these are comes from the Full Magic Pack's English keyword list
(`data/magic.mse-game/keywords_en` in
[MagicSetEditorPacks/Full-Magic-Pack](https://github.com/MagicSetEditorPacks/Full-Magic-Pack),
380 keywords, read 2026-11-28): `this_or_that` is in 84 reminders,
`{paramN}` 68, `english_number_a` 31, `for_mana_costs` 9, plural ifs and
`english_number` a few each. The pack has no license, so its file isn't
in this repository; the tests (`crates/mse/src/keywords_tests.rs`) use
keyword blocks written in its style, with Magic's reminder texts, and the
fixtures' real keywords (Monster Hunter's Pack, the Pirate Set's Letter of
Marque and Flood). Not translated (kept, not drawn): `has_pt()`,
`is_spell()` and other tests of the card, `handle_action_rt`,
`handle_merged_rt`, `english_singular`/`english_plural`, `protection_code`
and the like.

### The set symbol

MSE's set symbol (`set_info`'s `symbol`, an `.mse-symbol` file in the
package) is shapes of control points (lines and Bézier curves),
symmetries (rotated or reflected copies) and groups, each shape combined
with those under it: `merge`, `subtract`, `intersection`, `difference`,
`overlap` (on top, with its own border) and `border` (`mse::symbol`, read
as MagicSetEditor2's `render/symbol/viewer.cpp` draws it). Import draws
it as an SVG: MSE's interior is the shape (black), and MSE's border inside
the symbol (the line round an overlapping shape, `border` shapes) is drawn
with `class="outline"`, which the app draws in the rarity's outline
color ([card-format.md](card-format.md#set-symbols)); MSE's outer border
is the app's own outline round the shape. The combine modes are SVG masks.
A new set (or one without a symbol) gets it as
`template/set-symbol/symbol.svg` ([templates.md](templates.md#set-symbol));
importing into a set with a symbol saves it as
`template/set-symbol/symbol (imported).svg` and leaves the set's symbol
alone. Select the imported file in **Set symbol overview** and choose
**Use on cards** to switch. Export
takes the symbol cards show: `set.toml`'s `symbol` if it has one, else
the template's. The SVG holds MSE's text in
a `<metadata>` element, so export writes it back byte for byte while the
SVG is unchanged; an SVG drawn or edited elsewhere goes out as its filled
paths (each subpath a shape, holes `subtract`, scaled into MSE's box),
without strokes, masks, clip paths, images or text (a warning), and one
of more than 4,000 points isn't exported (a warning). MSE takes only its
own symbol files, not images, as a set symbol.

### Faces and layouts

A card's later faces are MSE's `_2`, `_3`, `_4` fields (`name_2`,
`casting_cost_2`, `rule_text_2`, `image_2`, …), the card's `[[faces]]`.
The layout comes from the card's stylesheet (else the set's) and its
`dfc_type` option:

| MSE stylesheet | `layout` | Export |
| --- | --- | --- |
| `m15-mainframe-dfc` (and others with `dfc`, `transform`, `double`), `dfc_type: transforming` | `transform` | `m15-mainframe-dfc`, `dfc_type: transforming` |
| the same, `dfc_type: modal …` | `modal_dfc` | `m15-mainframe-dfc`, `dfc_type: modal with standard flags` |
| `m15-split-fusable`, `…split…` | `split` (fuse from the text) | `m15-split-fusable` |
| `m15-aftermath` | `split`, `split_kind = "aftermath"` | `m15-aftermath` |
| `m15-adventure` | `adventure` | `m15-adventure` |
| `m15-flip`, `new-flip` | `flip` | `m15-flip` |
| `m15-mainframe-battles` | `battle` | `m15-mainframe-battles` |
| `m15-saga` | `saga` | `m15-saga`: the text in `special_text`, the reminder in `chapter_text`, each chapter in `level_N_text` |
| `m15-token` | `token` | `m15-token` |
| `m15-leveler` (and others with `leveler`) | `leveler` | `m15-leveler`: the card's own text in `rule_text`, the first two levels' ranges in `level_1`, `level_2`, their P/T in `power_2`/`toughness_2`, `power_3`/`toughness_3` and their text in `level_2_text`, `level_3_text` |
| a planeswalker's type line | — | `m15-planeswalker` |
| a second face with a one-face stylesheet | `transform` (a warning) | — |

On import, a leveler with an empty `level_2_text` or `level_3_text`
uses the corresponding `rule_text_2` or `rule_text_3` (the `new-leveler`
frame). These are level bands, not additional faces.

Some planeswalker frames such as `m15-mainframe-planeswalker` have
no `rule_text`. Import takes the printed abilities in `special_text`,
or the individual `level_N_text` boxes when that is empty. Printed
costs such as `[-2]:` become `-2:`; a separate `loyalty_cost_N` applies
only when that ability doesn't already have a cost.

`layout` is written only when the type line wouldn't give it. A saga's
text is MSE's `special_text` (the chapters as printed), else its
`chapter_text` and one `I — …` line per `level_N_text`. A leveler's is
`rule_text` then a `LEVEL 2-6` line, a P/T line and the text of each
level band ([card-format.md](card-format.md#leveler-cards)); MSE's frame
has two level bands, so a third level and on go out in the last band's
text as those lines (a warning) and come back as levels. Meld and class
cards have no MSE frame: they go out with the set's stylesheet and a
warning (a meld card's melded face as its `_2` fields, read back as a
transform card; `meld_with` and `melds_into` don't survive the trip).

### What's kept

Everything else a card has a value for (MSE's `notes`, `card_code_text`,
`copyright`, `watermark`, a card's own `stylesheet` and `styling_data`,
`extra_data`, …) goes in the card file's `[mse]` table, as MSE wrote it
(tags included), and back out on export, so MSE → app → MSE keeps it. A
card's stylesheet goes back unless its layout changed. Times
(`time_created`), `has_styling` and empty fields aren't kept. The set's
stylesheet, its `styling` block, `game_version`, `stylesheet_version` and
the rest of `set_info` go in `set.toml`'s `[mse]` (a set imported before
keywords were read has them there as `keywords`, written back as they
were); export writes the styling back when it uses that stylesheet.

### What's lost

- On import: tags' formatting other than `<i>` (MSE's `<i-auto>` reminder
  text loses its tag; the app draws text in parentheses in italics
  anyway), the set symbol's outer border (the app draws its own outline)
  and a symmetry's clipping (MSE doesn't draw it either), keyword reminder scripts beyond the
  functions in [Keywords](#keywords) (kept for export, not drawn), a frame color with
  both `multicolor` and `hybrid` (drawn gold; MSE adds gold as a band)
  and borders other than black, white and silver.
- On export: an SVG set symbol's strokes, masks, clip paths, images and
  text (one not from MSE), art prompts, art styles, archetypes, lore links, flags,
  `printed_art`, other art versions (only the art shown goes), a whole-card
  `card_image`, more than four faces; meld and class frames (above);
  borderless borders. A card file that doesn't parse is skipped (the
  report says so).
