# Print runs

> **Implemented; decisions below.** Print runs replaced the pick order
> (`pickorder.toml`, the Pick Order tab and the `pickorder` CLI), which
> sets from before move away from on open ([Migration](#migration)).

A **print run** says what to print and how: 24 Play Boosters for a draft
night, a playset of every card, a cube pool. A set has any number of runs,
one file each in `print/` (`print/draft-night.toml`), each with its own
print settings (paper, bleed, gap, crop marks, backs).

Code: `card::print_run` (the model, generation, edits, checks,
migration), `crates/print` (the PDF), the Print Run tab in
`crates/app/src/card_tab/run_*.rs`, Print… and New Print Run… in
`crates/app/src/workspace/print_runs.rs`, the CLI in `print_cli.rs` and
`run_cli.rs`.

## Decisions

1. **Proxies** are extra normal cards, from a list or a filter, printed
   like any card: no stamp, no other look.
2. The PDF prints **no booster number in the margin**; the footer naming
   the boosters on each page (and where those starting mid-page start)
   is enough. The preview shows labels and dividers.
3. **New sets start with no run.** Print… (`⌘P`) with no runs opens New
   Print Run…, Play Booster first (24 boosters: 8 players × 3).
4. The 2027 **"Booster Pack"** shape (no foil commons or uncommons, foil
   not guaranteed): not now ([TODO.md](../TODO.md)).
5. **Foils are off by default** for draft and classic boosters
   (`foil_one_in = 0`); the rates are poorly sourced.
6. **No cross-set runs**: a run draws from its own set ([TODO.md](../TODO.md)).
7. **Regenerate discards hand edits**, after a confirmation when the
   print was edited; no pinning.
8. The **`pickorder` CLI is gone**, with no alias; `print --order/--packs/--seed` too.

And while building:

- A pick order that printed in pick order or print sheets migrates to a
  `proxies` run with its list and `order = "list"` or `"sheets"` (and
  its seed), so it prints exactly the same cards in the same order; the
  draft's "pool with `[counts]`" mapping would have lost the list's order.
- `[extras] basic_lands` rotate through the set's basics continuing
  from booster to booster (booster 1 Forest, Island; booster 2 Mountain,
  Plains, …), so every basic comes equally often over the run.
- Hand edits rewrite `[generated]` afresh (machine-written, always last
  in the file); comments inside it don't survive an edit. The recipe's
  comments do.

## Terms

- **Print run** (the *recipe*): kind, parameters, seed, extras and print
  settings; small and hand-editable, the top of the file.
- **Generated print**: the result under `[generated]` in the same file:
  groups (boosters, or one group), each copy in print order with its art
  version and foil mark. The PDF prints this.
- **Booster**: one group of a booster run, slot order, then its extras.
- **Page**: one 9-up PDF page (3 × 3, 63 × 88 mm). Not Wizards' **print
  sheet**, the uncut 121-card factory sheet of one rarity
  ([print-sheets.md](print-sheets.md)). The UI says "page".

## The file

Every run has the same top-level keys; `kind` picks which table applies.
Card references are card file stems.

```toml
# print/draft-night.toml
name = "Draft night"
kind = "play-booster"      # play-booster | draft-booster | classic-booster | sealed | playset | pool | proxies
seed = 36591
exclude = ["island"]       # never drawn (any kind)

[booster]                  # booster kinds; sealed's boosters too
count = 24

[extras]                   # per booster, after its cards
basic_lands = 1
proxies = 1
proxy_cards = ["shivan_dragon", "counterspell"]   # or "all", "uncommon+", "rare+", "mythic"

[print]
paper = "a4"               # "a4" or "letter"
bleed_mm = 0               # 0–5
crop_marks = true
gap_mm = 0                 # 0–10
backs = false              # a page of card backs (back.png) after each page
quality = "standard"       # "high" (600 dpi), "standard" (300 dpi) or "draft" (200 dpi)
jpeg_quality = 85          # 1–100; left out: 92 high, 85 standard, 80 draft
split_every = 24           # booster runs: a PDF per 24 boosters; 0: one PDF
split_pages = 0            # other runs: a PDF per this many pages; 0: one PDF

[generated]
recipe = "9f3c2a17"        # the recipe's hash when generated
edited = false             # true once changed by hand

[[generated.group]]
label = "Booster 1"
cards = [
  "shivan_dragon v2",      # [<n> ]<card>[ v<art>[/<back art>]][ foil][ +proxy | +land]
  "giant_growth",
  "delver_of_secrets v1/2",
  "counterspell foil",     # the foil wildcard
  "island +land",
  "counterspell +proxy",
]
```

One string per copy, so a hand edit is one line and a diff is readable.
`v<n>` is the art version (left out: the card's printed art, cycling
through `printed_art` copy by copy); `/<n>` the back's, for double-faced
cards (`v/2` for the back alone). `4 counterspell` is four copies, their
art cycling through `printed_art`; generation writes these compact lines
for non-booster kinds, and writes `v<n>` per copy wherever a card prints
more than one version and its copies aren't together, so the PDF prints
the same art as the preview.

The other kinds' tables:

```toml
kind = "draft-booster"     # 2009–2023: 1 R/M, 3 U, 10 C, 1 basic land
[booster]
count = 24
foil_one_in = 0            # 0: no foils; 6: a foil of any rarity replaces the last common in 1 booster in 6

kind = "classic-booster"   # 1993–2008: 1 R, 3 U, 11 C, no land
[booster]
count = 36
foil_one_in = 0
mythics = "as-rare"        # "as-rare" (each as often as a rare) or "exclude"
special_slot = false       # Time Spiral: 1 R, 1 special (timeshifted), 3 U, 10 C
slots = []                 # any booster kind: ["rare", "uncommon 3", "common 10", "land"]
                           # slots: rare, mythic, uncommon, common, guest, special, land, wildcard, foil

kind = "sealed"            # players × boosters, grouped "Player 3 · Booster 2"
[sealed]
players = 8
boosters = 6
booster = "play-booster"   # any booster kind; its [booster] keys apply

kind = "playset"
[playset]
copies = 4
basic_lands = 0            # copies of each basic land
order = "name"             # "name" or "rarity" (rarity, colour, name)
[counts]                   # per-card copies, any non-booster kind
shivan_dragon = 1

kind = "pool"              # a cube or sealed pool: copies per rarity
[pool]
mythic = 1
rare = 1
uncommon = 2
common = 6
special = 1
basic_land = 0
order = "sheets"           # "sheets" (rarity runs striped by colour, print-sheets.md) or "rarity"

kind = "proxies"           # N of every card, or a list in its order
[proxies]
all = 0                    # N of every card; 0 uses cards
cards = ["4 counterspell", "shivan_dragon"]
order = "list"             # "list" or "sheets" (striped, from the seed)
```

Values that don't read are reported (the warnings strip, `run check`)
and their defaults used; only TOML that doesn't parse is an error.

## Generation

On request only (**Generate** / **Regenerate**, `run generate`), and
deterministic: the same recipe, cards and seed give the same generated
print on every machine (SplitMix64). The **pool** is every card in
`card/` that reads, minus tokens and `exclude`; a proxies list may name
any card, tokens included.

Booster kinds fill slots in order and print in that order (rare first,
land and wildcards last, extras after):

| Kind | Slots | Notes and sources |
| --- | --- | --- |
| play-booster | 1 R/M, 3 U, 6 C, 1 C or special guest (1.5%), 1 basic land, 1 wildcard, 1 foil wildcard = 14 | Wildcards: C 8/24, U 13/24, R/M 3/24. Wizards "Collecting Bloomburrow"; MTG Wiki "Play Booster"; lethe.xyz MKM ([Background](#background-odds-and-pool-sizes)). Confidence: slots high, wildcard split medium. |
| draft-booster | 1 R/M, 3 U, 10 C, 1 basic land = 15 | MTG Wiki "Booster pack". Mythic M ÷ (2R + M), about 1 in 7–8. Land slot: a basic, else a common land, else a common. Foil rate low confidence (off). |
| classic-booster | 1 R, 3 U, 11 C = 15 | MTG Wiki "Booster pack": no land slot, no mythics (Shards of Alara, 2008, added them). Time Spiral: `special_slot`. Planar Chaos and Future Sight only via `slots`. |

- **No duplicates in a booster** (its slots); a slot whose rarity is used
  up takes the nearest that has cards (a rare slot a mythic, then
  commons, uncommons, rares, mythics, special). Too small a pool gives
  shorter boosters, with a warning.
- **Foil** is a mark only: printed like any card, labelled in the preview.
- **Sealed**: `players × boosters` boosters, in player order.
- **Playset / proxies**: copies as given, in `order` or list order;
  **pool**: copies per rarity, in print sheets or by rarity.
- **Art**: copies of a card cycle through its printed art versions in run
  order; the result is written per copy where it matters (`v2`), so a
  hand edit sticks.

## Extras

At the end of every booster, marked `+land` / `+proxy`:

- `basic_lands = n`: n basics, rotating through the set's basic lands,
  each booster continuing where the last stopped. No basics in the set:
  a note, none added.
- `proxies = n`: n extra cards from `proxy_cards`: a list of cards, dealt
  round-robin over the boosters (each comes equally often: "everyone
  gets a Shivan Dragon"), or a filter (`"all"`, `"uncommon+"`, `"rare+"`,
  `"mythic"`, basics never) drawn by the seed, not one already in that
  booster.

## Editing and warnings

Both layers are editable, in the tab or the TOML:

- **Recipe**: the header: the kind; its numbers as fields (boosters,
  players and boosters each, playset copies and basic lands, proxies of
  every card, pool counts M · R · U · C · S · lands), typed in with
  − / + beside them (shift: ±10), Enter or leaving the field applies,
  Esc puts the number back, and a number outside 1–999 (0–999 for pool
  counts and basic lands) is refused with a note; the rest as dropdowns
  (foils, mythics, extras, order, pool presets, seed with Reshuffle,
  print setup); or `exclude`, `[counts]` and lists in the TOML. Changing
  it doesn't regenerate.
- **Generated print**: right-click a card for **Replace with…** (a picker,
  the same rarity first), **Add a Card to Booster N…**, its art versions,
  **Foil** and **Remove**; drag a card onto another to move it before or
  after it (between boosters too). A compact line splits into one line
  per copy first. Any such edit sets `edited = true`.

Warnings, in the strip under the header (and from `run check`):

- **Out of date**: the recipe's hash differs from `[generated] recipe`:
  "the run changed after this print was generated", with **Regenerate**
  (which asks first when `edited`). `[print]` changes don't count.
- **Edited**: changed by hand; Regenerate would discard the edits.
- **Unused cards**: pool cards in no group. A warning for playset, pool
  and proxies with `all` (they mean to cover the set); a collapsed note
  for booster runs ("12 cards not in any booster ▸"). Excluded cards,
  0-count cards, tokens, and basics in booster runs don't count; cards
  added to the set after generation show up here.
- **Missing**: generated cards with no card file: skipped when printing,
  with **Remove missing**. Renaming or deleting a card in the app rewrites
  every run (recipe and generated); restoring it from the archive puts
  it back.
- **Short boosters**: boosters with fewer cards than their slots.
- Values in the file that don't read.

## The Print Run tab

- **Tree and menus**: `print/` shows in the file tree like any folder;
  a run file opens a Print Run tab. File ▸ New Print Run… asks for the
  kind (Play Booster first), then writes `print/<kind>.toml` with a new
  seed and generates it; rename it in the tree, change it in the header.
  File ▸ Open Print Run (`⌘⇧R`) opens the last-used run (else the first,
  else New Print Run…). Print… (`⌘P`) prints the active run tab's run;
  else the only run; else asks which. The set overview lists the runs
  (kind, boosters or copies, pages, ⚠ when out of date) with New Print
  Run… and Print….
- **Toolbar**: List · Preview · TOML · History (`⌘E` goes List → Preview
  → TOML). The header: the run's name and totals (boosters, copies,
  backs, pages, spare slots); the number fields and dropdowns;
  **Print setup** (quality, paper, bleed, gap, files, crop marks, backs)
  with a summary beside it ("300 dpi · A4 · a PDF per 24 boosters");
  **Generate**/**Regenerate**; **Print…**; the warnings strip.
- **List**: what the recipe leaves out or changes, then the groups: one
  row per booster with its cards small, in order, Foil/Land/Proxy marks;
  click a row's label to collapse it.
- **Preview**: pages as they print (back pages and double-faced cards'
  backs as in the PDF, zoom, click to open a card). Each booster's first
  card carries a "Booster 3" label, consecutive boosters alternate a
  faint tint, a line marks where one starts mid-page, and the page label
  names the boosters on it ("Page 2 of 38 · A4 · boosters 2–3").
- **History**: the file's versions from the set's history.

## The PDF

`export/print/<code>-<run>-<paper>.pdf`. Copies in generated order,
groups one after another with **no page breaks** (a booster starts
wherever the last ended, so no paper is wasted): cut the pages in order,
keep the stack, and deal it into boosters by the footer. Footer per page:
set, run, page n of m, the boosters on it and where those starting
mid-page start ("boosters 2–3 (3 from card 6)"), paper. Layout (9-up,
63 × 88 mm, centred), bleed, crop marks, backs pages (mirrored for duplex
printing on the long edge) and double-faced cards' backs (behind their
fronts with back pages, else a card of their own after each copy) are as
before.

**Each different image is drawn once per print job and embedded once
per file**: a card printed 40 times is one JPEG in the PDF, drawn 40
times. So a PDF's size is about its different images (cards × art
versions) times the size of one, plus a few kilobytes a page.

### Quality

`quality` sets the cards' pixels; their size on paper doesn't change
(bleed and crop marks are laid out in millimetres, so they stay exact):

| Quality | dpi | Card (no bleed) | JPEG | One card image | Draft night (24 boosters, 44 pages, 29 images) | 192-booster sealed (329 pages, 30 images) |
| --- | --- | --- | --- | --- | --- | --- |
| `high` | 600 | 1488 × 2078 | 92 | ~1.05 MB | 30.7 MB (0.70 MB/page), 5.9 s | 32.2 MB (0.10 MB/page), 6.1 s |
| `standard` (default) | 300 | 744 × 1039 | 85 | ~0.26 MB | 7.5 MB (0.17 MB/page), 2.6 s | 8.4 MB (0.026 MB/page), 2.6 s |
| `draft` | 200 | 496 × 693 | 80 | ~0.11 MB | 3.3 MB (0.08 MB/page), 2.6 s | 4.1 MB (0.012 MB/page), 2.6 s |

Measured on the sample set (31 cards, Codex art), release build, Apple
silicon, 2026-11-22. Per page depends on how often cards repeat; per
image is what grows with a bigger set. 300 dpi is what most print shops
and home printers ask for; `high` is for a shop that wants 600.
`jpeg_quality` overrides the quality's JPEG setting. Runs without
`quality` print at `standard`; before November 2026 every PDF was
`high`.

### Splitting

`split_every = 24` (booster runs) writes one PDF per 24 boosters,
`<code>-<run>-<paper>-boosters-1-24.pdf`, `…-boosters-25-48.pdf` and so
on; `split_pages = 40` (other runs) one per 40 pages of fronts,
`…-pages-1-40.pdf`. Each file starts on a fresh page (its last page may
have spare slots), its footer's page numbers start again at 1, and the
booster numbers stay the run's ("page 1 of 41 · booster 25"). A run that
fits in one file, or 0, writes the usual single file. Each file embeds
the images its own pages use; the job draws each image once for all of
them. The 192-booster sealed run split every 24 is 8 files, 333 pages
(4 more than unsplit, one part-page per file), 58.4 MB in 2.6 s at
`standard` (each file embeds most of the set's 30 images: 6.9–7.7 MB).

### Printing

Print… says what will print, then which files it writes (a split job
lists them), and draws and writes in the background: the status bar
shows "Drawing 12/30 cards…" then "Printing 120/329 pages…" with
**✕ Cancel print**, and the app stays usable. Files are written as
`.pdf.tmp` and renamed at the end, so a cancelled or failed job leaves
nothing behind. One PDF opens in Preview; a split job opens its folder
(`export/print/`) in Finder. Files from an earlier split with other
ranges stay in the folder until removed.

## CLI

```bash
mtg-ai-set-creator print <set-dir> [<run>] [--paper …] [--bleed mm] [--gap mm] [--crop-marks|--no-crop-marks] [--backs] [--quality high|standard|draft] [--split-every n] [--stale-ok] [--out file.pdf]
mtg-ai-set-creator run <set-dir> list
mtg-ai-set-creator run <set-dir> new <name> --kind <kind> [--boosters n] [--players n] [--seed n]
mtg-ai-set-creator run <set-dir> generate [<run>] [--reshuffle] [--dry-run]
mtg-ai-set-creator run <set-dir> check [<run>]     # exit 1 when not generated, out of date or missing cards
mtg-ai-set-creator run <set-dir> migrate
```

`print` without `<run>` uses the only run, or lists them and fails; it
prints the generated print as saved and refuses an out-of-date run unless
`--stale-ok`; `--split-every` splits by boosters (or pages, for other
runs) and it says how long the job took. Details: [cli.md](cli.md#run).

## Migration

Opening a set with `pickorder.toml` and no `print/` (or `run migrate`)
writes `print/default.toml` and generates it, printing exactly what the
old PDF printed:

- `order = "packs"` → `play-booster`, `count = packs`, the same seed, the
  set's cards the old list didn't name in `exclude` (the old packs drew
  from the listed cards only; the draw itself differs, as the pool is
  now in file-name order);
- `order = "sheets"` → `proxies` with the list (copies and order kept,
  0-copy items dropped), `order = "sheets"`, the same seed: the same
  cards in the same order;
- `order = "pick"` → `proxies` with the list, `order = "list"`;
- `[print]` minus `order`/`seed`/`packs` → the run's `[print]`.

`pickorder.toml` then goes to the archive (`.mtg/archive/`, restorable
from File ▸ Archive…) and the change is one history commit. The pick
ranking, its comments and `[limited]` are dropped: nothing else read
them. The sample set has been migrated (`print/default.toml`) and has a
second run, `print/draft-night.toml` (24 Play Boosters, a basic land
extra in each).

## Background: odds and pool sizes

**Mythics.** Rares and mythics share one slot, printed on a sheet with
two of each rare to one of each mythic, so a mythic shows up in
M ÷ (2R + M) of boosters (1 in 7 for 60 R / 20 M) and each mythic half as
often as each rare.

**Play Booster wildcards** are approximate: Wizards publishes the slots,
not the rarity split. The rare-or-mythic share is from MTG Wiki's figures
since Bloomburrow (two rares or mythics in 23% of packs, three in 1%:
2p(1 − p) ≈ 0.22 and p² ≈ 0.016 give p ≈ 12.5%), the uncommon share from
lethe.xyz's Karlov Manor collation (about 52–57%), commons the rest. Both
wildcards use the same odds; real foil wildcards are probably more often
common. There is no List to draw special guests from: the guest slot
takes a special-rarity card of the set in 1.5% of boosters, else a common.

**Why the pool kind's 1 · 2 · 6.** How often one particular card of each
rarity is opened, relative to one particular rare:

| Era, example | Pack | Set (C / U / R / M) | Mythic | Common | Uncommon | Rare | Mythic |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Draft booster 2016, Kaladesh | 10 C, 3 U, 1 R/M, 1 land | 101 / 80 / 53 / 15 | 1 in 8.1 | 6.0× | 2.3× | 1 | 0.5× |
| Draft booster 2022, Dominaria United | 10 C, 3 U, 1 R/M, 1 land | 101 / 80 / 60 / 20 | 1 in 7 | 6.9× | 2.6× | 1 | 0.5× |
| Play booster 2024+, Bloomburrow | ~7 C, 3 U, 1 R/M, + wildcards, land | 81 / 100 / 60 / 20 | 1 in 7 | 6.0× | 2.1× | 1 | 0.5× |

Per card a common is 6–7× a rare in every era and an uncommon 2–2.6×;
mythics would be 0.5× but can't go below 1. Counting the Play Booster's
wildcards at the odds above, a common is about 5.3× and an uncommon 2.3×.
So 1 · 2 · 6 by default; `uncommon = 3`, `common = 7` is closer to the
draft-booster era. Such a set's pool is 80 + 200 + 486 = 766 cards (86
pages); 24 Play Boosters are 336 cards (38 pages).

Sources: Wizards of the Coast, "Collecting Bloomburrow" and "Collecting
Murders at Karlov Manor" (Play Booster contents); MTG Wiki, "Play
Booster", "Booster pack" and "Mythic rare"; lethe.xyz, "Murders at Karlov
Manor" collation; Scryfall set data (rarity counts); Wizards' release
notes for draft boosters until 2023.
