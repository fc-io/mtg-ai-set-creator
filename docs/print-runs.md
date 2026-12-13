# Print runs and boosters

> The [AI agent](agent.md) can do this for you: ask it to "make print
> runs for 24 draft boosters", "add a 4x proxies run" or "regenerate draft
> night", and it writes, sizes, generates and checks the files. The rest
> of this page is for when you want to do it by hand.

Boosters are made the way a factory makes them: first **print runs** (a
finite number of physical cards), then **boosters collated** from those
runs. Older sets move over when they open ([Migration](#migration)).

## The model

How Wizards of the Coast made a booster set (sources and details:
[print-sheets.md](print-sheets.md)):

1. **Print sheets**: cards are printed on large uncut sheets, one rarity
   to a sheet. The rare sheet holds each rare twice and each mythic once,
   so a mythic shows up half as often as a rare. Commons are often split
   over two sheets (C1/C2, A/B). A print run is so many sheets.
2. **Collation**: the cut cards go to collating machines in *runs*, a
   fixed sequence off a sheet. Each pack takes the next few cards from
   each run: one from the rare run, three from the uncommon run, ten
   from the common runs. Each card is in one pack at most, and the sheet
   layout makes sure neighbours differ in card and colour.
3. **Boosters**: what comes out. The number of packs is decided by how
   many cards were printed. Cards that don't fill a pack are left over.

The app keeps the two steps in two kinds of file:

| | Print run | Booster file |
| --- | --- | --- |
| Folder | `print runs/<run>.toml` | `boosters/<file>.toml` |
| Says | which cards are on a sheet and how often; how many sheets | the booster type, which runs feed which slot, how many boosters, extras, sealed grouping |
| Generated print | the run's physical copies in sheet order (one group) | the boosters, collated from the runs (a group each), plus each run's content hash |
| Prints | in sheet order: playsets, proxies, cubes, or sheets to cut and collate by hand | in booster order: deal the stack into boosters by the footer |

A run that is never collated is still useful on its own: a playset,
proxies of every card or a cube pool are plain print runs with no
booster step.

Both folders can have subfolders: `print runs/events/draft.toml` is the
run `events/draft`, the name booster files use for it, and moving it in
the file tree renames it in them. Cards are named by their id: the file
name, or the path in `card/` (`red/bolt`) when several card files share a
name; a plain name several share is an "Ambiguous" warning
([card-format.md](card-format.md#subfolders)).

Code: `card::print_run` (the model: `runs.rs` sheets, `collate.rs`
collation, `sizing.rs` sizing, `check.rs` warnings, `content.rs` runs as
boosters read them, `templates.rs` new files, `layout_migrate.rs` the
migration), `crates/print` (the PDF), the tabs in
`crates/app/src/card_tab/run_*.rs` (the Preview's size: `sheet_zoom.rs`), New Print
Run…, New Boosters… and Size runs in
`crates/app/src/workspace/print_runs.rs`, the Print page in
`crates/app/src/print_page/` and `workspace/print_page.rs`, the CLI in `runs_cli.rs` and
`print_cli.rs`.

## Terms

- **Print run**: one file in `print runs/`, usually one sheet type ("Rare
  sheet") printed some number of times. Its **physical copies** are its
  generated print.
- **Sheet**: what one sheet of a run holds: copies of each card by rarity,
  plus per-card overrides and listed cards. Not the 9-up **page** of the
  PDF; the UI says "page" for those.
- **Booster file**: one file in `boosters/`, a booster job: 24 Play
  Boosters for a draft night, 8 players × 6 for sealed.
- **Slot**: a position in a booster: rare, uncommon, common, guest
  (common or special guest), land, wildcard, foil, special, mythic.
- **Source**: the runs a slot takes its cards from (`[sources]`).
- **Collation**: making the boosters from the runs' copies, each copy
  used at most once.
- **Leftover**: a physical copy no booster took. **Shortfall**: a slot's
  runs have fewer copies than the boosters asked for need.

## Print run files

```toml
# print runs/rare-sheet.toml
name = "Rare sheet"
kind = "print-run"
template = "rare-mythic"   # where it started: rare-mythic, uncommon, common, common-a, common-b, basic-lands, all, cube, custom
seed = 134322              # the sheet order
exclude = []               # cards never printed

[sheet]
sheets = 2                 # how many of this sheet are printed
total = 30                 # more than 0: stop after this many copies (a partial last sheet)
# copies of each card on one sheet, by rarity
mythic = 1
rare = 2
uncommon = 0
common = 0
special = 0
basic_land = 0
# part = 1                 # with parts: this run takes part 1 of 2 of those cards
# parts = 2
order = "sheets"           # "sheets" (striped by colour), "rarity", "name" or "list"
cards = []                 # listed cards, copies per sheet: "4 counterspell" (any card, tokens too)

[counts]                   # per card: copies on one sheet, overriding its rarity's
shivan_dragon = 3

[print]
paper = "a4"
bleed_mm = 0
crop_marks = true
gap_mm = 0
backs = false
quality = "standard"
split_pages = 0            # a PDF per this many pages; 0: one PDF

[generated]
recipe = "1f0c22aa"
edited = false

[[generated.group]]
label = "Rare sheet"
cards = [
  "shivan_dragon",
  "bruna_the_fading_light",
  "bonecrusher_giant v2",
  …
]
```

What a run prints:

1. **The cards on its sheet**: every card of the set (not tokens, not
   `exclude`) whose rarity has copies on the sheet, or that `[counts]`
   names; then `cards`, listed cards of any kind. With `parts` > 1 the
   cards its rarities select are sorted by rarity, colour and name and
   dealt round robin into `parts` piles; the run keeps pile `part`. So
   commons A and B each get half of each colour.
2. **Times `sheets`**: each card's copies on one sheet times the sheets.
3. **Cut short by `total`**: when more than 0 and fewer than the sheets
   hold, the run prints exactly `total` copies, shared out over the cards
   in proportion to their copies (largest remainder). This is the
   partial last sheet that sizing writes.
4. **In `order`**: `sheets` lays the copies out as print sheets, striped
   by colour with each card's copies spread apart, from the seed
   ([print-sheets.md](print-sheets.md#what-the-app-does)), which is the
   order collation takes them in; `rarity` and `name` keep each card's
   copies together; `list` puts the listed cards first, in their order.

Templates (Print ▸ New Print Run…, `runs new --template`):

| Template | One sheet | Order | Use |
| --- | --- | --- | --- |
| Rare/mythic sheet (`rare-mythic`) | each rare ×2, each mythic ×1 | sheets | the rare slot |
| Uncommon sheet (`uncommon`) | each uncommon ×1 | sheets | the uncommon slot |
| Common sheet (`common`) | each common ×1 | sheets | the common slot |
| Commons split A/B (`common-a`, `common-b`) | half the commons each, mixed colours | sheets | the common slot, from both |
| Basic lands (`basic-lands`) | each basic land ×1 | sheets | the land slot, land extras |
| All cards N× (`all`) | every card ×4 (basics 0) | name | a playset, proxies |
| Cube pool (`cube`) | 1 M · 1 R · 2 U · 6 C · 1 S | sheets | a cube or sealed pool |
| Custom (`custom`) | nothing; list cards in `cards` | list | anything else |

The template only fills in the sheet; change any number afterwards.
Commons split A/B makes two files.

## Booster files

```toml
# boosters/draft-night.toml
name = "Draft night"
kind = "play-booster"      # play-booster | draft-booster | classic-booster
seed = 36591

[booster]
count = 24                 # boosters, or "fill": as many as the runs fill
foil_one_in = 0            # draft and classic: a foil replaces the last common in 1 booster in this many
special_slot = false       # classic: Time Spiral's 1 R, 1 special, 3 U, 10 C
slots = []                 # custom slots, overriding the type's: ["rare", "uncommon 3", "common 10"]

[sources]                  # which print runs feed which slot
rare = ["rare-sheet"]
uncommon = ["uncommon-sheet"]
common = ["common-sheet-a", "common-sheet-b"]
land = ["basic-lands"]
# guest, wildcard, foil, mythic, special: see "Sources" below

[sealed]                   # optional: grouped per player; the count is players × boosters
players = 8
boosters = 3

[extras]                   # per booster, after its cards
basic_lands = 1
lands_run = "basic-lands"  # the run they come from; "": the set's basics (not a run)
proxies = 0
proxy_cards = []           # cards, or "all", "uncommon+", "rare+", "mythic"
proxy_run = ""             # or a run they come from, in its order

[print]
paper = "a4"
quality = "standard"
split_every = 0            # a PDF per this many boosters; 0: one PDF

[generated]
recipe = "b46f8203"
edited = false
runs = { rare-sheet = "8ad1c7e0", uncommon-sheet = "0c9e…", … }   # each run's content hash when collated

[[generated.group]]
label = "Booster 1"
cards = ["gisela_the_broken_blade", "destined_lead", …, "island +land"]
```

Booster types and their slots (in print order; the token or ad slot of
real packs isn't printed):

| Type | Slots | Notes and sources |
| --- | --- | --- |
| `play-booster` | 1 R/M, 3 U, 6 C, 1 guest (C, or a special in 1.5%), 1 land, 1 wildcard, 1 foil wildcard = 14 | Wildcards: C 8/24, U 13/24, R/M 3/24. Wizards "Collecting Bloomburrow"; MTG Wiki "Play Booster"; lethe.xyz MKM ([Background](#background-odds-and-pool-sizes)). |
| `draft-booster` | 1 R/M, 3 U, 10 C, 1 land = 15 | 2009–2023. MTG Wiki "Booster pack". Foils off by default (`foil_one_in = 0`; the rates are poorly sourced). |
| `classic-booster` | 1 R, 3 U, 11 C = 15; Time Spiral: 1 R, 1 special, 3 U, 10 C | 1993–2008. For no mythics, leave them off the rare run. |
| custom (`slots`) | any of rare, mythic, uncommon, common, guest, special, land, wildcard, foil, with counts | Planar Chaos, Future Sight, cubes in packs… |

### Sources

`[sources]` maps a slot key to the runs it takes from. A slot without
a key falls back:

- `mythic` → the rare slot's runs;
- `guest` → the common slot's runs and the special slot's;
- `wildcard` → the rare, uncommon and common slots' runs;
- `foil` → the wildcard's runs.

So the usual file lists rare, uncommon, common and land, and the
flexible slots draw from all of them. A fixed slot with no runs collates
nothing and is noted. The booster configuration page shows each slot as
a dropdown, `common-sheet-a + common-sheet-b`, `default (4 runs)`, with
every run of the set to tick.

## Collation

**Generate** / **Regenerate** in the booster tab, `boosters generate`.
Deterministic: the same recipe, runs and seed give the same boosters on
every machine.

1. **Each run is a pile** of its physical copies in sheet order (its
   generated print, or what Generate would make when it has none),
   starting at a point the seed picks, as a run starts anywhere on its
   sheet. Copies of cards no longer in the set are left out (noted).
2. **Fixed slots first** (rare, uncommon, common, land, special,
   mythic), then the **varying** ones (guest, wildcard, foil). Boosters
   print in slot order, then their extras.
3. **A slot takes the next copy of its rarity** from its runs: from the
   run with the most of its copies left (as a fraction of what it
   started with), so runs feeding one slot, commons A and B, take turns
   and run out together. The rare slot takes whatever comes next on the
   rare sheet, rare or mythic, so mythics come as often as the sheet
   prints them.
4. **No card twice in a booster where avoidable**: a copy of a card
   already in the booster is skipped for the next one that isn't; only
   when every copy left is a card already in it does the booster get a
   duplicate.
5. **Without replacement**: each copy goes into one booster at most.
   Boosters + leftovers = what the runs printed, card by card (tested).
6. **Varying slots' rarities are shared out over the whole job** by the
   odds and shuffled by the seed (24 Play Boosters: 8 common, 13
   uncommon, 3 rare-or-mythic wildcards, and the same for the foil
   wildcard), so how many copies of each rarity a job takes is known in
   advance, which is what makes exact sizing possible. When a run has
   none of the rarity drawn left, the slot takes another rarity from its
   runs (noted). The guest slot is a special in 1.5% of boosters only
   when its runs have special cards.
7. `foil_one_in = n` (draft, classic): about 1 booster in n gets a foil
   wildcard instead of its last common; which ones, by the seed.
8. **A land slot** takes a basic land; when its runs have none left (a
   set without basics), a common.
9. **Extras**: `basic_lands` from `lands_run` (used up like a slot, so
   size the lands run for slot + extras) or, with no run, the set's
   basics rotating from booster to booster (not physical, unlimited);
   `proxies` from `proxy_run` in its order, else `proxy_cards` (a list
   dealt round robin, or a filter drawn by the seed), unlimited.
10. **`count = "fill"`**: as many complete boosters as the runs fill
    (every slot and run extra filled); the rest is left over.
11. **Sealed**: `players × boosters` boosters, labelled "Player 2 ·
    Booster 3".

Generation writes `[generated] runs = { … }`: each run's **content
hash** (the hash of its generated copies, in order) at the time, so the
file knows when a run changed since.

## Sizing: Size runs for N boosters

The booster configuration page's **Size runs for N** (Sources; N: the count, or the boosters
made with fill; `boosters size <file> <n>`) makes the runs fill exactly
N boosters, then collates them:

1. **Demand per slot**: a fixed slot needs N × its count copies of its
   rarity; a varying slot its share of each rarity, apportioned exactly
   as collation deals them; `foil_one_in` moves its foils from the
   common slot to the foil wildcard's runs; `lands_run` and `proxy_run`
   need N × their extras.
2. **Split over the slot's runs** in proportion to the copies of that
   rarity on each run's sheet, so commons A and B print each card as
   often.
3. **Each run**: `sheets` = the copies it must give ÷ copies on one sheet,
   rounded up; `total` = the copies it must give when a whole last sheet
   would be too many (else 0). The runs' sheets keep their real ratios:
   a rare sheet still prints rares twice as often as mythics.
4. **Missing runs are made**: a fixed slot with no runs gets one from its
   template (rare sheet, uncommon sheet, commons A and B when the set has
   at least 4 commons, else one common sheet, basic lands), added to
   `[sources]`. A set without basic lands has its land slot take the
   common runs.
5. The runs are generated and written (open tabs take the new text), the
   booster file's count set to N (unless sealed), and the boosters
   collated afresh, which discards hand edits (asked first).

24 Draft Boosters from a set of 15 rares, 5 mythics, 20 uncommons and 30
commons: rare sheet 35 a sheet, 1 sheet stopping at 24; uncommons 72;
commons A and B 120 each; basic lands 24. The sample set's 24 Draft
Boosters (Draft night): rare sheet 24 (2 sheets of 20, stopping at 24),
uncommon sheet 72, commons A and B 120 each, basic lands 24: no
leftovers, nothing short.

Sizing changes the runs; other booster files that use the same runs
then warn that a run changed.

## The agent

The agent makes and changes runs and booster files too, with the same
code: "create print runs for 24 draft boosters", "make a sealed event for
8 players", "regenerate draft night", "add a 4x proxies run". Its changes
apply at once, listed under the answer with a summary per action ("Size
runs for 24: rare-sheet 24, uncommon-sheet 72, …") and each file's TOML
diff, with Undo
([agent.md](agent.md#print-runs-and-boosters)).

## Warnings

In the warnings strip under the header (and from `runs check` /
`boosters check`; ✗ marks those that make `check` exit 1 and `print`
refuse without `--stale-ok`):

- ✗ **Not generated yet**.
- ✗ **Out of date**: the recipe changed after the print was generated
  (`[print]` changes don't count), with **Regenerate**.
- ✗ **Print run X changed: regenerate the boosters to use it.** A run's
  content hash isn't what the boosters were collated from (it was
  regenerated, edited by hand, or sized), with **Regenerate** (asking
  first when the boosters were edited by hand) and **Open run**.
  Renumbering cards changes no hash: runs and boosters name cards by
  file, never by collector number
  ([set-format.md](set-format.md#collector-numbers)).
- ✗ **Missing**: generated cards with no card file, skipped when printing,
  with **Remove missing**.
- **Print run X is missing**: a run in `[sources]` or `[extras]` has no
  file; it feeds nothing.
- **Shortfall**: "Rare sheet has 20 copies for the rare slot; 24
  boosters need 24." Per fixed slot, the copies of its rarity in its runs
  against N × its count. Size runs fixes it.
- **Short**: boosters with fewer cards than slots.
- **Leftovers** (a note): "12 commons from Common sheet A unused." Each
  run's copies no booster took, by rarity.
- **Not from any run**: copies the boosters hold that no run printed
  (cards added or replaced by hand).
- **Edited**: changed by hand; Regenerate would discard the edits.
- A print run's: **cards on the sheet but not printed** (cards added to
  the set since it was generated), and **Used by**: the booster files
  that use it, each opening its tab (or "used by no booster file: it
  prints on its own").
- Values in the file that don't read (their defaults are used; only TOML
  that doesn't parse is an error).

## Editing

Both layers are editable, in the tab or the TOML:

- **Recipe**: the configuration page (below). A run: its template
  (filling in the sheet), the numbers as fields (sheets, mythic, rare,
  uncommon, common, special and basic land copies per sheet, stop at),
  the order, the seed with Reshuffle. A booster file: the type (Play,
  Draft, Classic, Classic with the Time Spiral slot, or custom slots with
  a count per slot, written as `[booster] slots`), the count (a number,
  fill, or sealed with players × boosters each), foils, one dropdown per
  slot with the runs it takes from, the extras (and where they come
  from), the seed. Fields take a number
  typed in, − / + beside them (shift: ±10), Enter or leaving the field
  applies, Esc puts it back. Changing the recipe doesn't regenerate.
- **Generated print**: right-click a card for Replace with…, Add a Card
  to Booster N…, its art versions, Foil and Remove. Drag a card, in the
  List or the Preview, onto another to move it before it (the left half)
  or after it (the right half), between boosters too, or onto a
  booster's heading (the List's row heading, the Preview's "Booster 3"
  label) to put it at that booster's end, before its extras; a bar shows
  where it goes, and the view scrolls when you hold it near an edge. Any
  edit sets `edited = true`, and History keeps the version before it. A booster file edited by hand is then checked against its runs
  ("not from any run", leftovers).

Renaming or deleting a card in the app rewrites every print run and
booster file that names it; restoring it from the archive puts it back.

## The tabs

- **Tree and menus**: `print runs/` and `boosters/` show in the file
  tree; a file opens its tab. Print ▸ New Print Run… (the templates,
  Commons split A/B among them) and Print ▸ New Boosters… (the types:
  the new file takes the set's runs whose templates match the slots, and
  when a slot has none, sizes runs for 24 boosters, making them). Print ▸
  Open Print Run or Boosters (`⌘⇧R`) opens the last-used file. File ▸
  Print… (`⌥⇧⌘P`) opens the Print page ([Printing](#printing)), the active
  tab's file chosen.
- **Toolbar**: List · Preview · TOML · History (`⌘E` goes round them).
- **Header**: the name with, beside it, the cog button (**Generate New
  Booster Configuration**, or **Print Run Settings** for a run) and
  Generate when not generated or Regenerate when out of date; then the
  totals (boosters, copies, backs, pages, spare slots; a run's physical
  cards) and the warnings. No Print… here: printing is File ▸ Print….
- **Configuration page** (`card_tab/run_config.rs`, drawn by
  `run_config_view.rs`): the recipe as the Settings tab lays out
  settings, a section per part, each setting a line of instructions
  beside its dropdown, field, switch or button (stacked in a narrow pane;
  Tab moves between them). Boosters: Booster type (with what each type's
  pack holds; foils; custom slots' counts), Number of boosters (a number,
  fill, sealed players × boosters each), Sources (a dropdown per slot,
  Size runs for N), Extras per booster (basic lands and proxies, and
  where they come from), Seed (Reshuffle), Print setup (quality, paper,
  bleed, gap, files, crop marks, card backs). A run: Template, Copies on
  a sheet, Listed cards and overrides (counted, with Edit in TOML), Order,
  Seed (shuffled order only), Print setup. Each change is written to the
  recipe straight away (comments kept), so the print shows as out of date
  until it is generated; print setup never makes it out of date. The
  footer: **Generate Boosters** / **Generate Print Run** (asks first when
  that would discard hand edits, then shows the print), **Back** (keeps
  the changes) and **Discard Changes** (puts back the file as it was when
  the page opened).
- **List**: a booster a row (a run: one row of all its copies), each
  copy a small card with Foil/Land/Proxy marks; click a row's label to
  collapse it.
- **Preview**: the pages as they print (back pages and double-faced
  cards' backs as in the PDF, click to open a card). A booster's first
  card carries a "Booster 3" label, consecutive boosters alternate a
  faint tint, a line marks where one starts mid-page, and the page label
  names the boosters on it ("Page 2 of 44 · A4 · boosters 2–3").
- **Size and zoom** (`card_tab/sheet_zoom.rs`): at 100% a page is as
  wide as the pane but cards never narrower than 240 pt (readable text;
  a narrower pane scrolls sideways); the window's zoom (`⌘+`, `⌘−`,
  `⌘0`, [shortcuts.md](shortcuts.md#zoom)) multiplies that, as it scales
  the List's thumbnails and every other tab. Zoomed out, pages sit
  several to a row; they scroll both ways under the header. Card images
  are drawn for the size shown, so they stay sharp zoomed in.
- **History**: the file's versions from the set's history.

## The PDF

`export/print/<code>-<file>-<paper>.pdf` for a booster file,
`<code>-run-<run>-<paper>.pdf` for a print run. Copies in generated
order, groups one after another with **no page breaks**: cut the pages in
order, keep the stack, and deal it into boosters by the footer (set,
file, page n of m, the boosters on it and where those starting mid-page
start, paper). A run prints in sheet order. Layout (9-up, 63 × 88 mm,
centred), bleed, crop marks, backs pages (mirrored for duplex printing on
the long edge) and double-faced cards' backs (behind their fronts with
back pages, else a card of their own after each copy) are the same for
both.

**Each different image is drawn once per print job and embedded once
per file**: a card printed 40 times is one JPEG in the PDF.

### Quality

`quality` sets the cards' pixels; their size on paper doesn't change:

| Quality | dpi | Card (no bleed) | JPEG | One card image |
| --- | --- | --- | --- | --- |
| `high` | 600 | 1488 × 2078 | 92 | ~1.05 MB |
| `standard` (default) | 300 | 744 × 1039 | 85 | ~0.26 MB |
| `draft` | 200 | 496 × 693 | 80 | ~0.11 MB |

Measured on the sample set (31 cards, Codex art), release build, Apple
silicon, 2026-11-22: 24 Play Boosters (44 pages, 29 images) are 30.7 MB
at `high` in 5.9 s, 7.5 MB at `standard` in 2.6 s, 3.3 MB at `draft`. A
PDF's size is about its different images times one image, plus a few
kilobytes a page. `jpeg_quality` overrides the quality's JPEG setting.

### Splitting

`split_every = 24` (booster files) writes one PDF per 24 boosters,
`…-boosters-1-24.pdf`, `…-boosters-25-48.pdf`; `split_pages = 40`
(print runs) one per 40 pages of fronts, `…-pages-1-40.pdf`. Each file
starts on a fresh page, its footer's page numbers start again at 1, and
the booster numbers stay the job's.

### Printing

File ▸ Print… (`⌥⇧⌘P`, also "File: Print…" in the palette) opens the
**Print page**, a tab where you choose what to print:

- **Sources**: the set's booster files, then its print runs (each with
  what it makes, its pages and ⚠ when out of date), then **All cards (one
  of each)**, every card once by name (a print run made on the fly; its
  setup is kept for the window). The active booster or run tab's file
  comes chosen, else the last one used.
- **Summary**: cards (and how many different), pages and how many PDFs,
  where they go, and warnings: out of date, skipped cards, short
  boosters, no `back.png`. A file not generated yet has Open to Generate
  instead of Print.
- **Preview strip**: the first four pages as they print, 3 × 3 small
  cards each.
- **Print setup**: quality, paper, bleed, gap, files (split), crop marks
  and card backs, the same controls as the configuration page, written
  to the file's `[print]` as you change them.
- **Print** writes the PDFs.

They are drawn and written in the background: the page and the status bar show "Drawing 12/30 cards…"
then "Printing 120/329 pages…" with **✕ Cancel print**. Files are written
as `.pdf.tmp` and renamed at the end, so a cancelled or failed job leaves
nothing behind. One PDF opens in Preview; a split job opens its folder.

## CLI

```bash
mtg-ai-set-creator runs <set-dir> list
mtg-ai-set-creator runs <set-dir> new <name> --template <template> [--sheets n] [--seed n]
mtg-ai-set-creator runs <set-dir> generate [<run>] [--reshuffle] [--dry-run]
mtg-ai-set-creator runs <set-dir> check [<run>]
mtg-ai-set-creator runs <set-dir> migrate
mtg-ai-set-creator boosters <set-dir> list
mtg-ai-set-creator boosters <set-dir> new <name> --kind <kind> [--boosters n | --fill] [--players n --per-player n] [--seed n]
mtg-ai-set-creator boosters <set-dir> generate [<file>] [--reshuffle] [--dry-run]
mtg-ai-set-creator boosters <set-dir> check [<file>]
mtg-ai-set-creator boosters <set-dir> size [<file>] <n>
mtg-ai-set-creator print <set-dir> [boosters/<file> | "print runs/<run>" | <name>] [--paper …] [--quality …] [--split-every n] [--stale-ok] [--out file.pdf]
```

Details: [cli.md](cli.md#runs-and-boosters).

## Migration

A set from before (`print/<run>.toml`, kinds play-booster,
draft-booster, classic-booster, sealed, playset, pool, proxies) moves
over when it opens in the app, in a history commit of its own (or with
`runs <set-dir> migrate`):

- **playset** → a print run, template `all`, the copies per rarity, its
  order; **pool** → template `cube` with the pool's counts; **proxies**
  → template `all` (N of every card) or `custom` with the list in
  `[sheet] cards`. `exclude`, `[counts]` and `[print]` carry over, and the
  generated print is kept as it was: the same cards in the same order.
- **Booster kinds and sealed** → a booster file in `boosters/` (the type;
  sealed's players × boosters as `[sealed]`; count, foils, Time Spiral
  slot, custom slots, extras and `[print]` kept) **with its boosters
  kept**, and print runs holding exactly the copies those boosters use,
  by rarity: `<file>-rares` (rares and mythics), `-uncommons`,
  `-commons`, `-special`, `-lands` (per-card `[counts]`), feeding the
  matching slots. Nothing is left over, short or stale. A booster run
  that wasn't generated, or was out of date, is collated afresh from runs
  sized for its boosters instead (template runs), and the notice says so.
  `mythics = "exclude"` is dropped (leave mythics off the rare run).
- The old files go to the archive (`.mtg/archive/`, restorable from File
  ▸ Archive…); an empty `print/` goes.
- A set with the even older `pickorder.toml` (and none of these folders)
  gets `print runs/default.toml` (its list, printed the same) or, for
  packs, `boosters/default.toml` with runs sized for them.

The sample set was migrated and then rebuilt the new way: `print runs/`
has a rare sheet, an uncommon sheet, commons A and B and basic lands,
sized for `boosters/draft-night.toml` (24 Play Boosters with a basic
land extra from the lands run), plus `default.toml` (the old pick list)
and `proxies-4x.toml` (4 of every card).

## Decisions

1. **Two files, not one**: a print run is a finite set of physical
   cards; boosters are collated from runs and only from them. A run can
   feed several booster files and print on its own.
2. **Collation without replacement**: each copy is in one booster at
   most; a slot with no copies left stays empty (Short) rather than
   inventing one. Fill mode makes only complete boosters.
3. **Varying slots by quota**: wildcard and guest rarities are shared
   out over the job by the odds, not rolled per booster, so a job's
   demand per rarity is exact and runs can be sized to fill it.
4. **Sizing is exact**: whole sheets, the last one cut short (`total`),
   instead of always rounding up to whole sheets; the leftovers would
   otherwise be most of a sheet for small sets.
5. **Stale by content**: a booster file keeps each run's content hash,
   so a run regenerated with another seed or edited by hand warns, while
   a change to its `[print]` or comments doesn't.
6. **Regenerate discards hand edits**, after a confirmation; no pinning.
7. **Foils are off by default** for draft and classic boosters.
8. **No cross-set runs**: runs hold their own set's cards.
9. The `run` subcommand is gone (replaced by `runs` and `boosters`), with
   no alias.

## Background: odds and pool sizes

**Mythics.** Rares and mythics share one sheet, two of each rare to one
of each mythic, so a mythic shows up in M ÷ (2R + M) of boosters (1 in 7
for 60 R / 20 M) and each mythic half as often as each rare. The rare
sheet template prints exactly that; collation takes the sheet in order.

**Play Booster wildcards** are approximate: Wizards publishes the slots,
not the rarity split. The rare-or-mythic share is from MTG Wiki's figures
since Bloomburrow (two rares or mythics in 23% of packs, three in 1%:
p ≈ 12.5%), the uncommon share from lethe.xyz's Karlov Manor collation
(about 52–57%), commons the rest. Both wildcards use the same odds. There
is no List: the guest slot takes a special card of its runs in 1.5% of
boosters, else a common.

**Why the cube template's 1 · 2 · 6.** How often one particular card of
each rarity is opened, relative to one particular rare:

| Era, example | Pack | Set (C / U / R / M) | Mythic | Common | Uncommon | Rare | Mythic |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Draft booster 2016, Kaladesh | 10 C, 3 U, 1 R/M, 1 land | 101 / 80 / 53 / 15 | 1 in 8.1 | 6.0× | 2.3× | 1 | 0.5× |
| Draft booster 2022, Dominaria United | 10 C, 3 U, 1 R/M, 1 land | 101 / 80 / 60 / 20 | 1 in 7 | 6.9× | 2.6× | 1 | 0.5× |
| Play booster 2024+, Bloomburrow | ~7 C, 3 U, 1 R/M, + wildcards, land | 81 / 100 / 60 / 20 | 1 in 7 | 6.0× | 2.1× | 1 | 0.5× |

Per card a common is 6–7× a rare in every era and an uncommon 2–2.6×;
mythics would be 0.5× but can't go below 1 copy.

Sources: Wizards of the Coast, "Collecting Bloomburrow" and "Collecting
Murders at Karlov Manor"; MTG Wiki, "Play Booster", "Booster pack",
"Mythic rare" and "Print sheet"; lethe.xyz, "Murders at Karlov Manor"
and the collation pages ([print-sheets.md](print-sheets.md#sources));
Scryfall set data; Wizards' release notes for draft boosters until 2023.
