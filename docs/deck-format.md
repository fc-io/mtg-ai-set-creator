# Deck files

A constructed deck is one TOML file, `decks/<name>.toml`, in the
[Play library](play-mode.md#where-things-are-saved) (or in a set's own
`decks/` folder). The deck builder on Play Mode's **Constructed Decks** page writes
it as you build ([Constructed](play-mode.md#constructed)); you can also
write one by hand. The model is `card::decks` (`crates/card/src/decks.rs`,
`decks_layout.rs`).

```toml
# A constructed deck for Play Mode. Each line is a count and a card's id: its
# file name in card/ without .toml. [basics] are ordinary lands outside the set.
name = "Red-Green Stompy"
notes = "Curve out with two- and three-drops and burn the last points."
main = ["4 SWE:shock", "2 NOR:owl", "4 SWE:troll", "4 NOR:peak"]
sideboard = ["2 SWE:giant"]

[basics]
mountain = 10
forest = 8

[layout.main]
sort = "custom"
columns = [
    ["SWE:shock"],
    ["NOR:owl", "SWE:troll"],
    [],
    ["NOR:peak", { basic = "Mountain" }, { basic = "Forest" }],
]

[layout.sideboard]
sort = "color"
```

## The deck

- **`name`**: what the deck is called. Renaming a deck changes this, never
  the file's name, so the games played with it keep finding it.
- **`notes`**: what the deck is trying to do. A bot (an LLM opponent)
  playing the deck is told this.
- **`main`** and **`sideboard`**: lines of a count and a card: `4 shock`,
  `4x shock` or `shock` (one copy). A card of another set than the one the
  deck lives in carries that set's code: `2 SWE:shock`. In the Play
  library every card does, by the code Play Mode knows its set by
  (`sets.toml`). A card in a subfolder of `card/` goes by its path there:
  `red/bolt`. Counts are 1 to 250; the same card on two lines adds up.
- **`[basics]`**: ordinary basic lands that aren't cards of any set,
  `plains`, `island`, `swamp`, `mountain`, `forest`, each a count. They
  are in the main deck.

A line that doesn't read, a card no set in the pool has, a token, more
than four copies, a main deck under 60 cards or a sideboard over 15 are
**hints** the builder and Home show, never errors: the file saves and
the deck is listed whatever it holds. Only playing it needs every main
deck card to be found.

## `[layout]`: where the builder shows each card

The deck builder shows the main deck and the sideboard as columns of
cards, each card's copies one stack. `[layout.main]` and
`[layout.sideboard]` say how each area is laid out:

- **`sort`**: `"cost"` (by mana value, 0 to 6+, then lands), `"color"`
  (white, blue, black, red, green, multicolor, colorless, then lands) or
  `"custom"` (arranged by hand). A sorted area is laid out from its sort
  each time and keeps no columns.
- **`columns`** (custom only): the columns left to right, each a list of
  stacks top to bottom: a card as its line names it (`"SWE:shock"`), or
  an added basic as `{ basic = "Mountain" }`. An empty list is an empty
  column, kept until the area is sorted again.

The lists stay the truth for what the deck holds: the builder keeps
`main` and `sideboard` in the layout's order (left to right, top to
bottom), and a layout only says where each stack sits. One that names a
card the deck doesn't hold, names it twice, or isn't a layout at all is
**repaired** when the deck is read: what doesn't belong is left out,
cards it leaves out are put where they fit (lands with the lands, other
cards in the last column with a spell), and more than 16 columns join
the last. A deck without `[layout]` (every deck from before it) is laid
out by mana cost, and writing it adds nothing until you sort or drag.

A layout from a newer version keeps what this one doesn't know: a `sort`
it doesn't know shows as arranged by hand (its columns as written) and is
written back, and so is an entry of the columns that isn't a card or an
added basic (`{ group = "Removal" }`), in its place, never drawn. Sorting
the area, or arranging it here, makes it this version's.

## What else

Fields this version doesn't know, in the deck or in `[layout]`, are kept
as they were. A file of more than 500 lines, or more than 250 of one added
basic, doesn't read. The builder saves every change half a second after
the last one, and the library records the deck in its history once the
edits settle ("Save deck Red-Green Stompy"). Deleting a deck moves its
file to the library's archive, where Play Mode's **Recently Deleted**
restores it. A new deck's file is named after the deck, but never as one
of the devices Windows keeps the names of (`con`, `nul`, `com1`…): a deck
called "Con" is `con_2.toml`.
