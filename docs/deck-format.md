# Deck files

A constructed deck is one TOML file in its collection's folder of the
[Play library](play-mode.md#where-things-are-saved),
`collections/<collection>/decks/<deck name>.toml`, in any subfolder of `decks/` (or in a set's own `decks/`
folder). Play Mode's [Constructed](play-mode.md#constructed) view writes it
as you build; you can also write one by hand, and its TOML view edits the
file as text. The model is `card::decks` (`crates/card/src/decks.rs`,
`decks_layout.rs`); collections are `card::play::collections`, their formats `card::play::format`.

```toml
# A constructed deck for Play Mode. Each line is a count and a card: its set's
# code and its id, its file name in card/ without .toml (2 SWE:shock). main is
# the main deck, interest the cards of interest. [basics] are ordinary lands.
name = "Red-Green Stompy"
notes = "Curve out with two- and three-drops and burn the last points."
main = ["4 SWE:shock", "2 NOR:owl", "4 SWE:troll", "4 NOR:peak"]
sideboard = ["2 SWE:giant"]
interest = ["1 NOR:dragon", "SWE:hydra"]

[basics]
mountain = 10
forest = 8

[sideboard_basics]
mountain = 2

[layout.main]
sort = "custom"
columns = [
    ["SWE:shock"],
    ["NOR:owl", "SWE:troll"],
    [],
    ["NOR:peak", { basic = "Mountain" }, { basic = "Forest" }],
]
rows = [3, 1]

[layout.sideboard]
sort = "color"

[layout.interest]
sort = "free"
places = [{ card = "NOR:dragon", x = 0, y = 0 }, { card = "SWE:hydra", x = 140, y = 30 }]
```

## The deck

- **`name`**: what the deck is called. Renaming a deck changes this and
  renames its file after it (`Stompy.toml`, numbered when another deck of
  the collection has that name). A game keeps the deck's cards as it was
  played, so it needs the file no more.
- **`notes`**: what the deck is trying to do, written here (the deck's
  TOML view) or by the agent. A bot (an LLM opponent) playing the deck is
  told this.
- **`main`**, **`sideboard`** and **`interest`** (the cards of interest:
  cards to keep in mind for the deck, neither played nor sideboarded):
  lines of a count and a card: `4 shock`, `4x shock` or `shock` (one
  copy). A card of another set than the one the deck lives in carries that
  set's code: `2 SWE:shock`. In the Play library every card does, by the
  code Play Mode knows its set by (`sets.toml`).
- **How a card is named.** The set's code and the card's **id**, as print
  runs and booster files name cards ([print runs](print-runs.md)): its file
  name in `card/` without `.toml`, which stays when the card's name, text
  or folder changes; a card in a subfolder of `card/` whose file name
  another file shares goes by its path there (`red/bolt`). The code is the
  one `sets.toml` keeps for its set, which never changes, even when the
  set's own code does. Counts are 1 to 250; the same card on two lines
  adds up.
- **A card with only a name**, in quotes: `'4 "Lightning Bolt"'` (the
  line in single quotes, so TOML takes the double ones as they are). It is
  a card no set of the format has, such as one of an imported list
  ([below](#deck-lists-of-other-programs)): an empty card showing just its
  name. It is counted, sorted and laid out as any card (`[layout]` names it
  `'"Lightning Bolt"'`), and a game plays it as a blank card. The deck's
  hints say it is only a name.
- **`[basics]`**: ordinary basic lands that aren't cards of any set,
  `plains`, `island`, `swamp`, `mountain`, `forest`, each a count, in the
  main deck: the basics a game shuffles up. **`[sideboard_basics]`** and
  **`[interest_basics]`** are the other sections' own, counted the same
  way. The deck builder adds these only for a land [no set of the format
  has](play-mode.md#which-basic-land); a set's own is a line of `main` as any
  card (`10 SWE:mountain`).

A line naming a set this computer doesn't have stays as it is through every
save, sync and change of the agent's; the deck says which set is missing
([Sharing a collection](play-mode.md#sharing-a-collection)).

A line that doesn't read, a card no known set has, a token, more than
four copies (main deck and sideboard together), a main deck under 60
cards or a sideboard over 15 are **hints** the deck preview and Home
show, never errors; so is a card of a set outside its collection's format (a
**legality** lint, in any of the three sections). The file saves and the
deck is listed whatever it holds. Only playing it needs every main deck
card with an id to be found: a game draws on the format's sets and every set its
decks name.

## Card sources

Native Constructed decks keep `[card_sources]` for downloaded Magic
cards and their independent editable copies, keyed by the same
`CODE:file` strings as the main deck and sideboard. Each entry holds
the source identity, printing ID, Oracle ID when available, and a
fingerprint of the gameplay fields on every face. The keys, not local
paths, travel with a shared deck. Art, set symbols, personal notes and
Cards of Interest aren't part of this comparison. Plain lists and
Cockatrice files don't carry the native verification record. See
[originals and editable copies](magic-sets.md#originals-and-editable-copies)
for how to resolve differences.

## `[layout]`: where the preview shows each card

The deck preview shows each section as columns of cards, every copy a
card of its own. `[layout.main]`, `[layout.sideboard]` and
`[layout.interest]` say how each is laid out:

- **`sort`**: `"cost"` (by mana value, 0 to 6+, then lands), `"color"`
  (white, blue, black, red, green, multicolor, colorless, then lands),
  `"custom"` (arranged by hand in columns) or `"free"`
  (arranged by hand anywhere: **Custom** and **Free** in the preview). A
  sorted area is laid out from its sort
  each time, its lands [in piles of eight](play-mode.md#piles-of-eight), and
  keeps no columns or places.
- **`layout`** (cost and color only): `"free"` for a sorted area whose
  [layout is Free](play-mode.md#columns-and-free); left out, it is in
  columns. Versions from before this key show such an area's sort in columns,
  and keep the key. Beside `"custom"` it means nothing: an area arranged by
  hand says how by its sort.
- **`columns`** (custom only): the columns left to right, each a list of
  cards top to bottom: a card as its line names it (`"SWE:shock"`), or
  an added basic as `{ basic = "Mountain" }`. A card named once stands
  for all its copies, lying together there; one whose copies lie apart is
  named once for each, wherever it lies. An empty list is an empty
  column.
- **`rows`** (custom only): how many of the columns each row has, from the
  top: `[3, 1]` puts the first three in the first row and the fourth in a
  second, whatever the window's width. `0` is an empty row between others or
  above them. Empty columns before others are kept, as `[]` in `columns`: a card
  dropped left of all others puts as many first in every row.
  Empty columns after a row's last card, and empty rows after the last,
  aren't kept: the preview always draws more to drop on. Without `rows`, as in
  files from before it, the columns wrap to the width; a card dropped in the
  preview then keeps the rows they were drawn in. Columns that `rows` doesn't
  count join the last row. At most 64 columns to a row and 32 rows.
- **`card_width`** (free only): how wide its cards are drawn, in points at
  100% zoom (40 to 400). Without it, as in files from before it, they are as wide as the
  window makes those of the other sections. Versions before it do so
  too.
- **`places`** (free only): each card's place, `{ card = "SWE:shock",
  x = 140, y = 30 }` or `{ basic = "Mountain", x = …, y = … }`, in points
  from the section's top left at 100% zoom, to a tenth of a point (up to
  20000 either way: a place left of or above it is less than 0, which
  versions before this show at 0); a later one lies
  over an earlier. A card named once has its copies in a pile from there
  down, 24 points apart; one whose copies lie apart is named once for each. A
  card without a place goes [beside the others](play-mode.md#piles-of-eight).

The lists stay the truth for what the deck holds: the preview keeps
`main`, `sideboard` and `interest` in the layout's order (left to right, top to
bottom), and a layout only says where each copy sits. One that names a
card the deck doesn't hold, or more or fewer copies than it does, or
isn't a layout at all is **repaired** when the deck is read: what doesn't
belong is left out, the copies too many from the end, missing copies and
cards it leaves out are put where the app puts [what it
adds](play-mode.md#piles-of-eight) (a few of a card in the last column with a
spell), and more columns than an area keeps
(16 without `rows`) join the last. A deck without `[layout]` (every deck from before it) is laid
out by mana cost, and writing it adds nothing until you sort or drag.

A layout from a newer version keeps what this one doesn't know: a `sort`
it doesn't know shows as arranged by hand (its columns as written) and is
written back, and so is an entry of the columns that isn't a card or an
added basic (`{ group = "Removal" }`), in its place, never drawn. Sorting
the area, or arranging it here, makes it this version's.

## Deck lists of other programs

`card::deck_list` reads other programs' decks and writes them. A list of
up to 1 MB is read as:

- **Cockatrice's `.cod`**: the deck's name, its comments (the notes) and
  the zones `main` and `side`. Other zones are left out, and said;
  anything else it holds is passed over. A file with a DTD doesn't read.
- **Text**, as Cockatrice reads it: `4 Shock`, `4x Shock`, `[4] Shock`,
  `Shock` (one copy) or a count and a name with a tab between; after the
  name a printing, `(SWE) 12` or `(PLST) ABC-123`, and `*F*` for foil.
  Lines above the cards, before an empty line, that start with `//` are
  the deck's name and then its notes; other `//` lines are skipped. The
  sideboard is the lines marked `SB:`; without any, what follows a line
  starting with "Sideboard"; without that either, what follows the only
  empty line.
- **Arena's and deck sites' headings** in that text: About (its Name
  line), Deck, Commander and Companion (the main deck), Sideboard, and
  Maybeboard (the cards of interest). A companion that is in the sideboard
  too, as Arena writes it, is only there.

A count over 250 is capped and a section's lines after the 500th are left
out, both said. Each card is then looked for in the format's sets: by its
set's code (its own, Play Mode's or Cockatrice's) and collector number when
the name fits, else by name, in any case, without accents, in every
language the card has, by all its faces (`Fire // Ice`, `Fire/Ice`) or one
of them. Basic lands become [the format's own](play-mode.md#which-basic-land), or
added basics when none of its sets has one, unless the line names a set of the
format that has the card.

Without any of those, a name goes by its letters and digits alone when one
name of the format's sets has them, as in Cockatrice: `And Or` is `And/Or`.

Written, a deck's cards go by the names and set codes that
[exporting the set to Cockatrice](cli.md#export-cockatrice) writes. Neither a
list nor a `.cod` has the cards of interest. A list as text has a Deck and a
Sideboard heading, and is written so that Cockatrice (checked against the
rules of 3.0.2) reads each line as its card:

- **Names** are written as they are, but for signs Cockatrice takes for
  something else, which are left out: `[ ]`, `{ }`, `|`, a single `/`, and
  `( )` at the start, around digits, before a number or around a last word in
  capitals. `And/Or` is `And Or`; Cockatrice finds the card by its letters.
- **Printings** (`(SWE) 12`) are written when the set's code has three
  characters or more and the number is digits, with signs after them at most
  (`12★`). Of `12a` or `12/280` Cockatrice would read another number, so
  those cards go by name only.
- **Cards no list can name** for Cockatrice: a name that has to be found by
  its letters a to z and digits but has none (`火/水`), or shares them with
  another card of the deck's sets (`Æther Vial` beside `Aether Vial`). Copy
  Deck List says which; a `.cod` has every name as it is.
- **Which printing Cockatrice shows** of a name that several sets have goes
  by the card's [permanent ID](development.md#card-ids-for-cockatrice): a
  `.cod` has it as `uuid`, beside `setShortName` and `collectorNumber`,
  which Cockatrice doesn't go by. A pasted list has no place for it, and
  needs none: Cockatrice finds the ID by the set and number, while the
  dialog's box for reading them is ticked. A card of a [Magic
  set](magic-sets.md) goes by Scryfall's ID and set code, as in Cockatrice's
  own database, also when the set has another code here (`ICE2`). Cards with
  only a name, added basics and the cards of a Magic set that hasn't got its
  IDs yet (**Update Set**) have none, so Cockatrice shows the printing the
  person prefers.

## Flag and review thread

- **`flag`**: `flag = true` on a deck flagged for review, as on a card
  ([Flags](card-format.md#flags)). It isn't a card of the deck, no game
  or bot is told of it, and a deck without it is written as before.
- **The review thread** is a file per comment in the collection's `reviews/`,
  beside `decks/`, in the cards' format
  ([Review threads](card-format.md#review-threads)):

```text
collections/<collection>/reviews/<deck>/<UTC date>-<UTC time>-<login>.md
collections/SWE + NOR/reviews/Burn/20261206-154300-fredrik.md
```

`<deck>` is the deck's id, made as a card's: its file's name without
`.toml`, or its path in `decks/` (`aggro/Burn`) when decks in two folders
have that name, in any case. The threads follow their decks' ids, whatever
Play Mode does to a deck, and are recorded in the collection's own history with
them ("Comment on deck Burn"), so sharing the collection on GitHub shares the
threads too. A deck moved to another collection takes its thread there. In code: `card::play::reviews`
(`thread_folder`, `Library::follow_threads`, `Library::flag_deck`) on
`card::reviews`.

## What else

Fields this version doesn't know, in the deck or in `[layout]`, are kept
as they were. A file of more than 500 lines, or more than 250 of one added
basic, doesn't read. The deck preview saves every change half a second after
the last one, and the collection records the deck in its history once the
edits settle ("Save deck Red-Green Stompy"). Deleting a deck moves its
file to the library's archive, where Play Mode's **Recently Deleted**
restores it. A deck's file is named after the deck, with what a file
name can't hold on some platform (`/ \ : * ? " < > |`) as `-`, but never
as one of the devices Windows keeps the names of (`con`, `nul`, `com1`…):
a deck called "Con" is `Con deck.toml`. A name typed as
a file's ("Burn.toml") loses the ending: the file gets its own. A deck's **key**, which games
and the agent know it by, is its collection's folder and its path in `decks/`:
`SWE + NOR/Burn`, and `SWE + NOR/Aggro/Burn` for
`decks/Aggro/Burn.toml`. Decks from before collections were in
the library's `decks/` folder; Play Mode moves them into a collection
([Constructed](play-mode.md#libraries-from-before-deck-collections)).
