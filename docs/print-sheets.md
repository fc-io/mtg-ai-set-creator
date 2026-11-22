# Print sheets: the order cards are printed in

A print run (`print runs/<run>.toml`) with `order = "sheets"` (the
default for every template but "all cards") prints its copies in **print
sheets**, from the run's `seed`: rares and mythics, then uncommons, then
commons, each run striped by colour and with every card's copies spread
apart. Boosters are collated from runs in this order, so consecutive
copies a booster takes differ in card and colour
([print-runs.md](print-runs.md#collation)).

```toml
kind = "print-run"
seed = 36591       # the same seed always gives the same order

[sheet]
order = "sheets"   # "sheets", "rarity" or "name" (each card's copies together), "list"
```

Below: how Wizards of the Coast printed the sets this was modelled on,
and what the app does.

## How booster sets were printed and collated

Cards are printed on large uncut sheets, one rarity to a sheet, 11 × 11 =
121 cards (10 × 11 = 110 for large sets from Mirage to Ravnica), then cut
and fed into the collating machines in *runs*: a run is a fixed sequence
of cards off one sheet (or part of one). Each pack takes a few
consecutive cards from each run, so what a pack gets is decided by how the
sheet is laid out. Two ways of reading a sheet have been seen
(lethe.xyz): *striped* (early, Belgian printings: columns read in
synchronised stripes 2–5 cards deep) and *sequential* (US printings, and
everywhere today: row by row, wrapping round to the top).

Because a pack is a stretch of a run, R&D lays runs out so that a stretch
has no card twice and a spread of colours: each card appears two or three
times on a sheet, with different neighbours, and the commons often follow
a repeating colour pattern.

| Set | Sheets (per the sources) | Pack | Confidence |
| --- | --- | --- | --- |
| Invasion (2000) | 10 × 11 sheets: 110 rares ×1, 110 uncommons ×1, 110 commons ×1; basic lands on their own sheet. US printing: sequential collation; four common runs, A and B of 30 cards ×2, C and D of 25 ×2; run A repeats the colour pattern black, white, red, blue, green. Each pack takes 6 commons from A + B and 5 from C + D. | 11 C, 3 U, 1 R | High (lethe.xyz measured packs; MTG Wiki) |
| Mirrodin (2003), Ravnica (2005) | 10 × 11 sheets: two rare sheets of 44 rares ×1 and 22 uncommons ×3, two uncommon sheets of 22 uncommons ×5, one common sheet of 110 ×1 (88 R, 88 U, 110 C). So yes: in this era rares shared a sheet with uncommons printed three times as often. How those uncommons reached the uncommon slots isn't documented. | 11 C, 3 U, 1 R | Medium (MTG Wiki's table, not measured; lethe.xyz has no data for these sets) |
| Time Spiral (2006) | Back to 11 × 11: two rare sheets of 40 rares ×3 (+1 filler), two uncommon sheets of 40 ×3 (+1), a common sheet of 121 ×1, and a sheet of the 121 timeshifted cards ×1, which have their own slot: one timeshifted card a pack, so each is about 1.5× as rare as a rare. | 10 C, 3 U, 1 R, 1 timeshifted | Medium–high (MTG Wiki; the timeshifted slot is well known) |
| Shards of Alara (2008) on | The mythic rare's sheet: 53 rares ×2 + 15 mythics ×1 = 121, so a mythic is half as common as a rare (about 1 pack in 8). Uncommons 60 ×2 (+1 filler). Commons, 101: a sheet of 60 ×2 + 1 and one of 40 ×3 + 1, printed 3 : 2 so each common comes out equally often (the shared 101st a little less). | 10 C, 3 U, 1 R/M, 1 land | High |
| Zendikar (2009), Rise of the Eldrazi (2010) | As Shards. Measured US collation ("C1/C2"): each sheet is split into a 66-card run and a 55-card run: commons A (33 ×2), B (22 ×3), C1 (27 ×2 + the short-printed 101st) and C2 (18 ×3 + it); a pack is 3–4 A, 1–4 B, then C1 or C2. Uncommons: runs of 33 ×2 and 27 ×2. Rares: a 66-card run (29 rares ×2, 8 mythics) and a 55-card run (24 ×2, 7). Rise has 100 commons, so one card in C1 (Hand of Emrakul) and one in C2 (Ulamog's Crusher) are printed an extra time. Later C1/C2 sets alternate three colours in run A (often Jeskai or Mardu) and the other two in run B, so a pack nearly always has a common of every colour. | 10 C, 3 U, 1 R/M, 1 land, 1 ad | High (lethe.xyz) |
| Bloomburrow (2024), play boosters | Play boosters (since Murders at Karlov Manor): 6 commons, 1 common or List card, 3 uncommons, 1 rare/mythic, a wildcard, a foil wildcard, a land and a token or art card; sets of 81 C / 100 U / 60 R / 20 M. Sheets still go by rarity and are read sequentially; measured for Karlov Manor's Japanese printing: common runs of 7, 37 and 37 different cards, uncommon runs of 7, 56 and 37. Since 2016 extra products share the sheets, so the layouts can't be worked out from set sizes any more. | 14 playable cards | Low for the exact sheets (Bloomburrow's own runs weren't found); high for the pack contents (Wizards) |

Uncertain: the exact layout of any one sheet is reconstructed from opened
packs, not published; which rows a run uses is a guess (top 6 and bottom
5 rows are likely); Mirrodin's and Ravnica's mixed rare/uncommon sheets
rest on the wiki's table alone.

## What the app does

`card::print_run::sheets::sequence`, which a print run's generation uses;
the PDF and the tab's Preview print what it generated, and collation
takes the copies in this order:

1. **One run per rarity**, in this order: rares with mythics (one sheet,
   as since Shards), uncommons, commons, special cards, then basic lands
   (0 copies on most sheets, so not printed). Each card's copies
   are its count; nothing is added or padded.
2. **Each run is striped**, card by card:
   - a card or colour with more than half the copies left goes now
     (otherwise two of it would have to sit side by side later);
   - otherwise not the colour just printed, nor the colour of the card
     above on the page (pages are 3 × 3, filled row by row, so that is 3
     back), so neighbours differ across rows and down columns, even where
     one run ends and the next starts;
   - a colour that still has a card not printed in the last 10 (a draft
     booster's commons), so a stretch of a run holds no card twice when
     the run has that many different cards;
   - among colours with about as many copies left as the most, so none is
     left to clump at the end, the seed picks; within the colour, the card
     printed longest ago, so its cards take turns.
3. Each run is laid out 16 times with the seed's random numbers and the
   layout with the fewest alike neighbours (same card beside or above,
   then a card again within 10, then same colour beside or above) is kept.

The same counts and seed give the same order on every machine (a small
built-in random generator, SplitMix64); **Reshuffle** (the header's Seed dropdown) writes a new seed; Regenerate uses it.
A colour with more copies than all the others plus one can't be kept
apart; it then comes in stretches as short and even as possible. A
typical play-booster set (80 R/M, 200 U, 486 C) takes about a
millisecond.

### Why runs, and not packs

Two shapes were considered: sheets by rarity (as above) or the pages cut
into booster-like slices (1 rare, 3 uncommons, 10 commons each). Slices
were dropped:

- The counts don't come out even: with the cube template's 1 · 2 · 6, a
  60-rare set makes 60 rare slices but 486 commons fill only 48 slices of
  10 (play boosters have 7), so some packs would come out short or the
  counts would have to change. Runs keep every count exactly.
- A 14- or 15-card pack doesn't fit 9-up pages; packs would straddle
  pages anyway.
- Runs are what the factory does: separate runs per rarity, with packs
  drawn from consecutive stretches of each.

To make packs from the printout: cut the pages in order and keep the cut
cards in a stack (the rares come off first, then uncommons, then commons),
split the stack where the rarity changes, and deal each pack from the top
of each pile: 1 rare or mythic, 3 uncommons and 10 commons (or 7 for a
play booster). Consecutive cards of a pile are different cards in
different colours, so a pack has no duplicates and a spread of colours,
as a real one does. For a cube or a sealed pool, just shuffle.

To print boosters ready-made instead, let the app do this dealing: a
booster file (`boosters/`) collates its boosters from the runs by the real
slots, each copy used once ([print-runs.md](print-runs.md#collation)).

## Sources

- MTG Wiki, "Print sheet": sheet sizes, the per-set sheet table
  (Invasion, Mirrodin, Ravnica, Time Spiral, Shards of Alara, Zendikar,
  Rise of the Eldrazi), current practice, print runs.
- MTG Wiki, "Timeshifted", "Mythic rare", "Play Booster".
- The Collation Project (lethe.xyz/mtg/collation): "Collation Overview",
  "Striped Collation", "Sequential Collation", "The 101 Common Problem",
  "C1/C2 Common Collation", and the Invasion, Zendikar, Rise of the
  Eldrazi and Murders at Karlov Manor pages (measured from opened packs).
- Wizards of the Coast, "Collecting Bloomburrow" (pack contents and set
  counts, also in [print-runs.md](print-runs.md#background-odds-and-pool-sizes)).
