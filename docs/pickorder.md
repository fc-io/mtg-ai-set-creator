# The pick order and printing

`pickorder.toml`, at the set's root beside `set.toml`, says two things:

- the **pick order** for limited: the cards from the best pick to the
  worst, as a drafter (or a bot) should take them;
- **what to print**: the PDF from Print… (`⌘P`) has each card as many
  times as its count, in this order or, with `[print] order = "sheets"`,
  laid out like a booster print run ([print-sheets.md](print-sheets.md)).

```toml
# Pick order for limited (best pick first) and the order cards are printed in.
cards = [
  # bombs
  "2 shivan_dragon",
  "4 counterspell",   # the best common
  "4 lightning_bolt",
  "0 island",         # listed, not printed
]

[print]
paper = "a4"        # "a4" or "letter"
bleed_mm = 0        # printed past the cut line: 0, 1 or 3
crop_marks = true
gap_mm = 0          # between cards
backs = false       # a page of card backs (back.png) after each page
order = "sheets"    # "pick" (this list's order) or "sheets" (print runs)
seed = 36591        # shuffles "sheets"

[limited]           # copies per rarity for "Limited default"
mythic = 1
rare = 1
uncommon = 2
common = 6
special = 1
basic_land = 0
```

## `cards`

One string per card: `"<copies> <card>"`, where the card is its file name
in `cards/` without `.toml` (`counterspell` for `cards/counterspell.toml`).
Also read: `"4x counterspell"`, `"counterspell"` (4 copies) and
`"4 counterspell.toml"`; the app writes `"4 counterspell"`.

- Order matters: the first item is the first pick (and, with
  `order = "pick"`, the first card printed).
- `0` copies keeps a card in the pick order without printing it.
- A card listed twice counts once (the first); the rest are reported.
- A listed card with no file is reported as missing and skipped when
  printing; a card in `cards/` that isn't listed isn't printed (reported
  too).
- Items that don't read as `<copies> <card>` are reported and ignored.

Why a list of strings and not a `[[card]]` table per card: one line per
card, so reordering is moving a line (in any editor, or `sort`), a diff of
a change is one line, and a 200-card set is a 200-line file, not 600. A
comment on or above an item belongs to that card: when the app reorders or
renames cards it moves the comment with it.

## Without the file, and keeping it current

Without `pickorder.toml` the order is every card in `cards/` by file name,
4 copies each, which is also what printing uses. The file is written:

- when a set is created (`card::pickorder::create`: the app calls it when
  it opens a folder with no `cards/` yet, and project initialisation
  should too), and when the Pick Order tab is opened (`⌘⇧R`, the
  overview's "Pick order", File → Pick Order) for a set without one;
- **Reset to default (4× by name)** in the Pick Order tab writes the
  default list again and prints it in that order (`order = "pick"`; the
  other `[print]` settings stay);
- **Limited default (1R · 2U · 6C)** writes the limited default (below),
  after a bar in the tab has shown what it comes to, and prints it in
  print sheets with a new seed.

While the app is open it keeps the list current, editing only the
`cards` items and keeping the rest of the file (comments, spacing,
`[print]`) as it was:

- a card file that appears in `cards/` (a new card, a duplicate, the
  agent's, one copied in from Finder) is appended at the end with 4
  copies;
- renaming a card in the app's file tree renames its item, in place;
- deleting a card in the app removes its item; a card file deleted or
  renamed outside the app stays listed and is shown as missing, with
  **Remove missing** to drop such items.

## The Pick Order tab

`⌘⇧R`, the overview's "Pick order" or `pickorder.toml` in the tree. Its
toolbar switches between three views (`⌘E` goes round them):

- **List**: one row per item with a thumbnail (a double-faced card's back
  beside it, with where it prints), rarity, − / + for the count
  and move buttons; drag a row to move it. Above it, the totals, counted
  as the PDF prints them (`print::places`: copies, backs as cards of their
  own or behind their fronts, pages with back pages, spare slots; the
  same line as the `pickorder` CLI), the
  `[print]` settings and the buttons (Reset to default, Limited default,
  Remove missing, Add unlisted, Print…). **Print order** switches between
  Pick order and Print sheets (`[print] order`); with print sheets,
  **Reshuffle (seed …)** writes a new seed.
- **Print preview**: the cards as Print… lays them out, page by page
  (`print::layout`: 9 a page, 3 × 3 row by row, each item `count` times
  in the print order, `card::pickorder::sheets::sequence`, as the PDF,
  its copies cycling through the card's printed art versions as in the
  PDF,
  items with 0 copies or no readable card left out, as in the PDF), on
  the app's background without paper, bleed or crop marks; each page is
  labelled "Page 1 of 4 · A4", and the gap between cards follows
  `gap_mm`. Pages wrap side by side when the pane is wide enough.
  Double-faced cards' backs are placed as the PDF places them: with back
  pages (`backs` and a `back.png`), each page is followed by its back
  page, mirrored left to right, the backs behind their fronts and the
  card back behind the rest; without them, each copy's back follows it
  as a card of its own. Backs cycle through their own printed art
  versions, as fronts do.
  - In the pick order, drag a card onto another: its item, with all its copies, moves before
    that card's item (dropped on the left half of a copy) or after it
    (the right half); a line shows where it lands, at the start or end of
    that item's copies. The pages reflow when it is dropped. Print sheets
    are generated from the counts and seed, so their cards don't drag.
  - Hover a card for its name and count, with − and + for the count.
  - Click a card to open its tab.
  - `⌘+` / `⌘−` / `⌘0` zoom it (its own zoom, apart from the card
    preview's).
- **TOML**: the file.

Every change in the List or the Print preview edits the file's `cards`
items the same way, keeping comments, and saves itself. Both views follow
the file when it changes on disk and redraw cards when their files change.

## The limited default

**Limited default** (the Pick Order tab, or
`mtg-ai-set-creator pickorder <set-dir> --limited`) makes the list a
draft pool shaped like a real booster print run: every rare and mythic
once, every uncommon 2×, every common 6×, basic lands 0, special cards
once. The multipliers are the `[limited]` table's (added to the file
with the defaults the first time, so they can be changed; each is 0–999).

- **Order** (it is also the pick order): mythics, rares, uncommons,
  commons, special, then basic lands; within each, white, blue, black,
  red, green, multicolour, colourless, lands (by mana cost, as the
  overview groups them), then name. Card files that don't read go last
  with 0 copies.
- **Mythics** count as rares (1): a pool can't hold half a copy.
- **Basic lands** (type line `Basic … Land`) get `basic_land` copies, 0 by
  default: limited events and cube boxes supply basics apart from the
  pool, and printing five land types × 15 of each would dwarf a small
  set. They stay listed (0 copies, not printed). Non-basic lands go by
  their rarity.
- Comments on cards that stay are kept; items of cards that no longer
  have a file are dropped; `[print]` keeps its settings, with
  `order = "sheets"` and a new `seed`: the pool prints as rarity runs
  striped by colour, ready to be cut and dealt into packs
  ([print-sheets.md](print-sheets.md)).
- Before it replaces the list, the tab shows the result: cards (and how
  many are printed), copies, pages of 9, the empty slots on the last page
  and the counts now. Nothing is padded to fill the last page; raise a
  card's count by hand for that.

A typical play-booster set (81 C, 100 U, 60 R, 20 M, 5 basics) comes to
80 + 200 + 486 = 766 copies, 86 pages (8 slots spare); the sample set to
27 copies on 3 pages.

### Why 1 · 2 · 6: booster collation

How often one particular card of each rarity is opened, relative to one
particular rare. Rares and mythics share one slot, printed on a sheet with
two of each rare to one of each mythic, so a mythic shows up in
M ÷ (2R + M) of packs (about 1 in 8 or 1 in 7) and each mythic half as
often as each rare. Per card and pack: common = commons per pack ÷ C,
uncommon = 3 ÷ U, rare = (1 − mythic share) ÷ R.

| Era, example | Pack | Set (C / U / R / M) | Mythic | Common | Uncommon | Rare | Mythic |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Draft booster 2016, Kaladesh | 10 C, 3 U, 1 R/M, 1 land | 101 / 80 / 53 / 15 | 1 in 8.1 | 6.0× | 2.3× | 1 | 0.5× |
| Draft booster 2022, Dominaria United | 10 C, 3 U, 1 R/M, 1 land | 101 / 80 / 60 / 20 | 1 in 7 | 6.9× | 2.6× | 1 | 0.5× |
| Play booster 2024+, Bloomburrow (MKM, DSK alike) | ~7 C (6 + 1 common-or-List), 3 U, 1 R/M, + wildcard, foil, land, token | 81 / 100 / 60 / 20 | 1 in 7 | 6.0× | 2.1× | 1 | 0.5× |

Play boosters' wildcard and foil slots (any rarity) add a little of each
rarity on top and are left out. Counting packs instead of cards (one
rare-or-mythic per pack, so packs = R + M): Kaladesh needs 2.6 copies of
each uncommon and 6.7 of each common per pack's rare, Dominaria United
3.0 and 7.9, Bloomburrow 2.4 and 6.9.

So per card a common is 6–7× a rare in every era and an uncommon 2–2.6×;
mythics would be 0.5× but can't go below 1. The default rounds to the
nearest whole numbers that match today's play boosters exactly (2.1 → 2,
6.0 → 6) and stay within the draft-booster range: **1 · 2 · 6**. For a pool
to be cut into packs of the draft-booster era, `uncommon = 3`,
`common = 7` is closer.

Sources: Wizards of the Coast, "Collecting Bloomburrow" (set counts 81 /
100 / 60 / 20, Play Booster contents: 6–7 commons, 3 uncommons, a
wildcard, a rare or mythic, a foil, a land, a token or art card, 1.5% of
packs a List card in place of a common); Scryfall set data (rarity counts
of Kaladesh, Dominaria United, Murders at Karlov Manor, Duskmourn,
Foundations, whose counts of 90–91 commons include cards beyond the
main common sheet, so they were left out of the table); draft-booster contents (10 commons, 3 uncommons, a rare or mythic
"in about 1 in 8 packs", a basic land) as Wizards' release notes gave them
until 2023.

## `[print]`

| Key | Default | |
| --- | --- | --- |
| `paper` | `"a4"` | `"a4"` (210 × 297 mm) or `"letter"` (8.5 × 11 in) |
| `bleed_mm` | `0` | How far each card's image runs past its cut line, 0–5 mm (1 or 3 are usual). The card's edge pixels are extended outward and its rounded corners filled with its border colour. Between cards, bleed is cut back to half the gap, so cards never overlap; with no gap only the sheet's outer edges get it. |
| `crop_marks` | `true` | Thin lines in the margins on every cut line, for a guillotine or a ruler and knife. |
| `gap_mm` | `0` | Space between cards, 0–10 mm. |
| `order` | `"pick"` | The order copies print in: `"pick"`, the list's order with each card's copies together, or `"sheets"`, print runs by rarity (rares and mythics, uncommons, commons) striped by colour with copies spread apart ([print-sheets.md](print-sheets.md)). |
| `seed` | `0` | What `"sheets"` shuffles by: any whole number; the same seed always gives the same order. Written when `order = "sheets"` (Limited default and Reshuffle write a new one). |
| `backs` | `false` | After each page of fronts, a page of backs, mirrored left to right so they line up when printed double-sided, flipped on the long edge. The back is `back.png` (or `.jpg`) in the set's `assets/` or `template/` folder or its root. Without one, no backs are printed and the summary says so. A double-faced card's back is printed behind its front on the backs page; without backs, it is printed as a card of its own right after each copy of the front ([card-format.md](card-format.md#layouts-and-faces)). |

Unknown keys and invalid values are reported and the default is used.

## The PDF

Print… (`⌘P`, File → Print…, the Pick Order tab, the set overview) shows
a summary (cards, pages, what is skipped) and then writes
`<set>/export/print/<code>-<paper>.pdf` and opens it in Preview, where it
prints with the system dialog — print at **100% / actual size**, not
"scale to fit".

- 9 cards a page, 3 × 3, centred, each exactly 63 × 88 mm, row by row
  in the print order (`[print] order`).
- The cards are `card_render`'s 1488 × 2078 renders, about 600 dpi at that
  size, embedded once per card and art version (copies reuse the image)
  as JPEG at quality 92.
- A card with several printed art versions (`printed_art = [1, 3]`,
  `docs/card-format.md`) cycles through them over its copies, in order:
  4 copies are v1, v3, v1, v3 (`card::art_versions::art_for_copy`, which
  the Print preview uses too).
- Each page has a footer: the set's name and code, the page number and the
  paper.

From the command line:

```bash
mtg-ai-set-creator print <set-dir> [--paper a4|letter] [--bleed mm] [--gap mm] \
  [--crop-marks | --no-crop-marks] [--backs] [--order pick|sheets] [--seed n] [--out file.pdf]
```

Flags override the file's `[print]` settings (`--seed` implies
`--order sheets`). It prints the summary, then
the PDF's path and size.

```bash
mtg-ai-set-creator pickorder <set-dir> [--limited | --default] [--dry-run]
```

`--limited` writes the limited default (and print sheets with a new
seed), `--default` the 4×-by-name list (printed in that order), as the
tab's buttons do (`--dry-run` prints the file instead of writing
it); with neither it prints the cards, copies and pages the file has,
and its print order.
