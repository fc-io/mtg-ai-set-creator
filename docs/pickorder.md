# The pick order and printing

`pickorder.toml`, at the set's root beside `set.toml`, says two things:

- the **pick order** for limited: the cards from the best pick to the
  worst, as a drafter (or a bot) should take them;
- **what to print**: the PDF from Print… (`⌘P`) has the cards in exactly
  this order, each as many times as its count.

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
```

## `cards`

One string per card: `"<copies> <card>"`, where the card is its file name
in `cards/` without `.toml` (`counterspell` for `cards/counterspell.toml`).
Also read: `"4x counterspell"`, `"counterspell"` (4 copies) and
`"4 counterspell.toml"`; the app writes `"4 counterspell"`.

- Order matters: the first item is the first pick and the first card
  printed.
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
  default list again (the `[print]` settings stay).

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

- **List**: one row per item with a thumbnail, rarity, − / + for the count
  and move buttons; drag a row to move it. Above it, the totals, the
  `[print]` settings and the buttons (Reset to default, Remove missing,
  Add unlisted, Print…).
- **Print preview**: the cards as Print… lays them out, page by page
  (`print::layout`: 9 a page, 3 × 3 row by row, each item `count` times,
  items with 0 copies or no readable card left out, as in the PDF), on
  the app's background without paper, bleed or crop marks; each page is
  labelled "Page 1 of 4 · A4", and the gap between cards follows
  `gap_mm`. Pages wrap side by side when the pane is wide enough.
  - Drag a card onto another: its item, with all its copies, moves before
    that card's item (dropped on the left half of a copy) or after it
    (the right half); a line shows where it lands, at the start or end of
    that item's copies. The pages reflow when it is dropped.
  - Hover a card for its name and count, with − and + for the count.
  - Click a card to open its tab.
  - `⌘+` / `⌘−` / `⌘0` zoom it (its own zoom, apart from the card
    preview's).
- **TOML**: the file.

Every change in the List or the Print preview edits the file's `cards`
items the same way, keeping comments, and saves itself. Both views follow
the file when it changes on disk and redraw cards when their files change.

## `[print]`

| Key | Default | |
| --- | --- | --- |
| `paper` | `"a4"` | `"a4"` (210 × 297 mm) or `"letter"` (8.5 × 11 in) |
| `bleed_mm` | `0` | How far each card's image runs past its cut line, 0–5 mm (1 or 3 are usual). The card's edge pixels are extended outward and its rounded corners filled with its border colour. Between cards, bleed is cut back to half the gap, so cards never overlap; with no gap only the sheet's outer edges get it. |
| `crop_marks` | `true` | Thin lines in the margins on every cut line, for a guillotine or a ruler and knife. |
| `gap_mm` | `0` | Space between cards, 0–10 mm. |
| `backs` | `false` | After each page of fronts, a page of backs, mirrored left to right so they line up when printed double-sided, flipped on the long edge. The back is `back.png` (or `.jpg`) in the set's `assets/` or `template/` folder or its root. Without one, no backs are printed and the summary says so. |

Unknown keys and invalid values are reported and the default is used.

## The PDF

Print… (`⌘P`, File → Print…, the Pick Order tab, the set overview) shows
a summary (cards, pages, what is skipped) and then writes
`<set>/export/print/<code>-<paper>.pdf` and opens it in Preview, where it
prints with the system dialog — print at **100% / actual size**, not
"scale to fit".

- 9 cards a page, 3 × 3, centred, each exactly 63 × 88 mm.
- The cards are `card_render`'s 1488 × 2078 renders, about 600 dpi at that
  size, embedded once per card (copies reuse the image) as JPEG at
  quality 92.
- Each page has a footer: the set's name and code, the page number and the
  paper.

From the command line:

```bash
mtg-ai-set-creator print <set-dir> [--paper a4|letter] [--bleed mm] [--gap mm] \
  [--crop-marks | --no-crop-marks] [--backs] [--out file.pdf]
```

Flags override the file's `[print]` settings. It prints the summary, then
the PDF's path and size.
