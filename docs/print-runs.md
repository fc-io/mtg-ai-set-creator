# Print runs

> **Draft — for discussion.** Nothing here is built yet. It replaces the
> pick order ([pickorder.md](pickorder.md)) once agreed.

A **print run** says what to print and how: 24 Play Boosters for a draft
night, a playset of every card, a cube pool. A set has any number of runs,
one file each in `print/` (`print/draft-night.toml`). `pickorder.toml`, the
Pick Order tab, drag ranking and "Limited default" go away; the print
settings (paper, bleed, gap, crop marks, backs) move into each run.

## Terms

- **Print run** (the *recipe*): kind, parameters, seed, extras and print
  settings; small and hand-editable, the top of the file.
- **Generated print**: the concrete result under `[generated]` in the same
  file: groups (boosters, or one group for a playset), each copy in print
  order with its art version and foil mark. The PDF prints this.
- **Booster**: one group of a booster run, slot order, then its extras.
- **Page**: one 9-up PDF page (3 × 3, 63 × 88 mm). Not to be confused with
  Wizards' **print sheet**, the uncut 121-card (11 × 11) factory sheet
  of one rarity ([print-sheets.md](print-sheets.md)). The UI says "page".

## The file

Every run has the same top-level keys; `kind` picks which kind table
applies. Card references are card file stems, as today.

```toml
# print/draft-night.toml
name = "Draft night"
kind = "play-booster"      # play-booster | draft-booster | classic-booster | sealed | playset | pool | proxies
seed = 36591
exclude = ["island"]       # never drawn (any kind)

[booster]                  # booster kinds and sealed
count = 24

[extras]                   # per booster, after its cards
proxies = 1
proxy_cards = ["shivan_dragon", "counterspell"]   # or proxy_cards = "rare+" (see Extras)
basic_lands = 0

[print]                    # was pickorder.toml's [print]; same keys and defaults minus order/seed/packs
paper = "a4"
bleed_mm = 0
gap_mm = 0
crop_marks = true
backs = false

[generated]
recipe = "9f3c2a17"        # hash of the recipe when generated (all but [print] and [generated])
edited = false             # true once the generated print was changed by hand

[[generated.group]]
label = "Booster 1"
cards = [
  "shivan_dragon v2",      # <card>[ v<art>[/<back art>]][ foil][ +proxy | +land]
  "giant_growth",
  "delver_of_secrets v1/v2",
  "counterspell foil",     # the foil wildcard
  "counterspell +proxy",
]
```

One string per copy, so a hand edit is one line and a diff is readable.
`v<n>` is the art version (omitted: the card's first printed art); `/<n>`
the back's, for double-faced cards. `4 counterspell` is shorthand for four
copies, art cycling through `printed_art` as today
(`art_versions::art_for_copy`); generation writes it for non-booster
kinds to keep a 766-card pool readable.

The other kinds' tables (each file also has `[print]` and `[generated]`):

```toml
kind = "draft-booster"     # 2009–2023: 10 C, 3 U, 1 R/M, 1 basic land
[booster]
count = 24
foil_one_in = 0            # 0: no foils; 6: a foil of any rarity replaces a common in 1 pack in 6

kind = "classic-booster"   # 1993–2008: 11 C, 3 U, 1 R, no land, no mythic
[booster]
count = 36
mythics = "as-rare"        # "as-rare" or "exclude", for sets that have them
special_slot = false       # true: Time Spiral's shape, 10 C, 3 U, 1 R, 1 special (timeshifted)
slots = []                 # optional override for any booster kind, e.g. ["rare", "uncommon 3", "common 10", "land"]

kind = "sealed"            # boosters per player, grouped "Player 3 · Booster 2"
[sealed]
players = 8
boosters = 6
booster = "play-booster"   # any booster kind; its [booster] keys apply (count is players × boosters)

kind = "playset"           # 4 of each card
[playset]
copies = 4
basic_lands = 0            # copies of each basic land
order = "name"             # "name" or "rarity" (rarity, colour, name, as the overview groups)
[counts]                   # per-card overrides (any non-booster kind)
shivan_dragon = 1

kind = "pool"              # cube or sealed pool: copies per rarity (was "Limited default")
[pool]
mythic = 1
rare = 1
uncommon = 2
common = 6
special = 1
basic_land = 0
order = "sheets"           # "sheets" (striped runs, print-sheets.md) or "rarity"

kind = "proxies"           # N of each card, or a chosen list in its order
[proxies]
all = 0                    # N of every card; 0 uses `cards`
cards = ["4 counterspell", "1 shivan_dragon"]
```

Unknown keys round-trip; the app edits with `toml_edit`, keeping comments.

## Generation

On request only (**Generate** / **Regenerate**), deterministic: the same
recipe, cards and seed give the same generated print on every machine
(SplitMix64, as today). The **pool** is every card in `card/` that reads,
minus tokens and `exclude`.

Booster kinds fill slots in order and print in that order (rare first,
land and wildcards last, extras after):

| Kind | Slots | Notes and sources |
| --- | --- | --- |
| play-booster | 1 R/M, 3 U, 6 C, 1 C or special guest (1.5%), 1 basic land, 1 wildcard, 1 foil wildcard = 14 | Today's `pickorder::packs`, unchanged: wildcard C 8/24, U 13/24, R/M 3/24. Wizards "Collecting Bloomburrow"; MTG Wiki "Play Booster"; lethe.xyz MKM. Confidence: slots high, wildcard split medium. |
| draft-booster | 1 R/M, 3 U, 10 C, 1 basic land = 15 | MTG Wiki "Booster pack" (Draft Booster): 10 C, 3 U, 1 R/M, 1 basic land, a token/ad card (not printed), a foil of any rarity sometimes replacing a common. Mythic M ÷ (2R + M), about 1 in 8 (1 in 7.4 from Zendikar Rising, MTG Wiki "Mythic rare"). Some sets put a common non-basic in the land slot (guildgates in GRN/RNA, gain lands in FRF): basic, else a common land, else a common, as play-booster does. Confidence: slots high, foil rate low (off by default). |
| classic-booster | 1 R, 3 U, 11 C = 15 | MTG Wiki "Booster pack": the original 15 (Alpha on; basics took common slots in early sets, not modelled). No land slot, no mythics (Shards of Alara, 2008, added them). Foils (Urza's Legacy on) replaced a common, about 1 in 100 packs at first: `foil_one_in = 100` if wanted, low confidence. Time Spiral: 10 C, 3 U, 1 R, 1 timeshifted (`special_slot`, filled from `special` rarity). Planar Chaos (8 C, 2 U, 1 R, 3 timeshifted C, 1 timeshifted U/R) and Future Sight (varying futureshifted) only via `slots`. Confidence: high for the 15, medium–high Time Spiral, medium Planar Chaos. |

- **No duplicates in a booster**; a slot whose rarity is used up takes the
  nearest that has cards (today's fallback chain). Too small a pool gives
  shorter boosters, with a warning.
- **Foil** is a mark only (`foil`): printed like any card, labelled in the
  preview.
- **Sealed**: `players × boosters` boosters, in player order.
  **Playset / proxies**: copies as given, in `order` or list order.
  **Pool**: copies per rarity (mythics as rares), today's `sheets::sequence`.
- **Art**: copies of a card cycle through its printed art versions in run
  order; the result is written per copy (`v2`), so a hand edit sticks.

## Extras

At the end of every booster, marked `+proxy` / `+land`:

- `basic_lands = n`: n basics, rotating through the set's basic lands
  (booster 1 gets Plains, Island…, booster 2 starts one later) so the
  whole run holds them evenly. No basics in the set: a warning, none added.
- `proxies = n`: n extra cards from `proxy_cards`, either a list of cards
  (dealt round-robin over the boosters, so each comes equally often:
  "everyone gets a Shivan Dragon") or a filter, `"all"`, `"rare+"`,
  `"uncommon+"`, drawn by the seed, not one already in that booster.
  Proposed use: test cards you want seen, or chase rares in every pack.

## Editing and warnings

Both layers are editable, in the tab or the TOML:

- **Recipe**: kind, parameters, `exclude`, `[counts]`, the proxy list, the
  seed (**Reshuffle** writes a new one). Changing it does not regenerate.
- **Generated print**: click a card for **Replace with…** (a picker,
  same rarity first), change its art version or foil mark, remove it, add a
  card to a booster, drag to swap two cards or move one between boosters.
  Any such edit sets `edited = true`.

Warnings, in a bar above the List and Preview (and from the CLI):

- **Out of date**: the recipe's hash differs from `[generated] recipe`:
  "The run changed after this print was generated." **Regenerate**
  (asks first when `edited`, since hand edits are lost). `[print]` changes
  don't count: they don't change what's printed, only how.
- **Unused cards**: pool cards in no group, listed by name. Shown as a
  warning for playset, pool and proxies with `all` (they mean to cover the
  set) and as a collapsed note for booster kinds (24 boosters can't hold
  every rare). `exclude`d cards and 0-count cards don't count; cards added
  to the set after generation show up here too.
- **Missing**: a generated card whose file is gone; skipped when printing,
  **Remove missing**. Renaming or deleting a card in the app rewrites
  every run (recipe and generated), as `pickorder::rename/remove` do now.
- **Short boosters**: boosters with fewer cards than their slots.

## The Print run tab

- **Tree and menus**: `print/` shows as a **Print runs** folder; each run
  opens a tab. File → New Print Run… (name and kind, then a bar with the
  kind's main numbers) writes and generates one. The set overview lists
  the runs (kind, boosters or copies, pages, warnings). `⌘⇧R` opens the
  last-used run (or New Print Run… when there are none); Print… (`⌘P`)
  prints the current run tab's, else the last-used.
- **Toolbar**: List · Preview · TOML · History (`⌘E` cycles), beside them
  Generate/Regenerate, Reshuffle, Print setup ▾ (as today) and **Print…**.
  A header line gives the totals (`print::places`, as now): boosters,
  copies, pages, spare slots, backs.
- **List**: the recipe as a small form (kind fields, extras, exclude,
  counts), then the groups: one row per booster with its thumbnails in
  order, rarity dots, foil and extra marks, collapsible.
- **Preview**: pages as today (back pages, DFC backs, zoom, click to
  open). Each booster's first card gets a "Booster 3" label on its top
  edge, consecutive boosters alternate a faint tint behind their cards,
  and a divider line marks where one ends mid-page. The page label names
  the boosters on it ("Page 2 of 38 · A4 · boosters 2–3"). Drag to swap,
  hover for name with Replace… and art version.
- **History**: the file's versions from the set's history, as card tabs.

## The PDF

`export/print/<code>-<run>-<paper>.pdf`. Copies in generated order, groups
one after another with **no page breaks** (a booster starts wherever the
last ended, so no paper is wasted); cut the pages in order, keep the
stack, and deal it into boosters by the footer. Footer per page: set,
run name, page n of m, the boosters on it with where each starts
("boosters 2 (from card 6)–3"), paper. Layout, bleed, crop marks, backs
pages (mirrored), DFC backs (behind their fronts with backs, else a card
of their own after each copy) and image embedding are unchanged
([pickorder.md](pickorder.md#the-pdf)).

## CLI

```bash
mtg-ai-set-creator print <set-dir> [<run>] [--paper …] [--bleed mm] [--gap mm] [--crop-marks|--no-crop-marks] [--backs] [--out file.pdf]
mtg-ai-set-creator run <set-dir> list
mtg-ai-set-creator run <set-dir> new <name> --kind <kind> [--boosters n] [--players n] [--seed n]
mtg-ai-set-creator run <set-dir> generate <run> [--reshuffle] [--dry-run]
mtg-ai-set-creator run <set-dir> check <run>        # totals and warnings; exit 1 on out-of-date or missing
```

`print` without `<run>` uses the only run, or lists them and fails. It
prints the generated print as saved and refuses an out-of-date run unless
`--stale-ok`. `pickorder` and `print --order/--packs/--seed` are removed.

## Migration

Opening a set with `pickorder.toml` and no `print/` (and the `run
migrate` subcommand) writes `print/default.toml` and generates it, so it
prints exactly what the old PDF printed (same algorithms and seed):

- `order = "packs"` → `play-booster`, `count = packs`, same seed;
- `order = "sheets"` with `[limited]` → `pool` with those multipliers and
  seed; counts that differ from them become `[counts]`;
- otherwise → `proxies` with the `cards` list (copies and order kept);
- `[print]` minus `order`/`seed`/`packs` → the run's `[print]`.

`pickorder.toml` then goes to the archive (`.mtg/archive/`, restorable)
and the change is one history commit. The pick ranking itself is
dropped: nothing else reads it. New sets get `print/playset.toml`
(playset, 4×, ungenerated until first opened). The sample set is
migrated in the same commit as the code.

## Code

- `card::pickorder` (+ `_limited`, `_packs`, `_sheets`, tests) →
  `card::print_run` (model, `toml_edit` edits, rename/delete sync, hash,
  warnings) and `print_run::generate` (`sheets::sequence` and the packs
  slots move here, generalised to `slots`).
- App `card_tab/pick_{order,menu,header,preview}.rs`,
  `workspace/pick_order.rs`, `pickorder_cli.rs` → `print_run_tab/`
  (preview drawing reused) and `run_cli.rs`; tree/archive fixups target
  `print/*.toml`.
- `print::places` takes generated groups instead of items + order.
- Docs: `pickorder.md` is replaced by this; `print-sheets.md` stays as
  background for the pool kind.

## Open questions

1. Proxies: is "extra cards from a list or filter" what Fredrik means,
   or should a proxy also look different (a "proxy" stamp, no set
   symbol)?
2. Should the PDF print a tiny booster number in the margin beside the
   first card of each booster, so a cut stack can be checked without
   the footer?
3. New sets: a default `playset` run, or no run until Print… asks?
4. Play Boosters change in 2027 (MTG Wiki: "Booster Packs" from Nauctis,
   no foil commons/uncommons, foil not guaranteed). Add a `2027` variant,
   or wait?
5. Default foil rates for draft/classic boosters are poorly sourced;
   keep them off by default?
6. Should a run be able to draw from another set's cards (e.g. a cube
   across sets), or strictly its own set?
7. Generated-print hand edits: keep them across a regenerate where
   possible (e.g. pinned cards), or always discard after confirming?
8. Keep a hidden `pickorder` CLI alias for one release, or remove at once?
