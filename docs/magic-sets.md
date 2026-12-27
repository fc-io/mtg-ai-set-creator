# Magic sets

Real Magic sets, with their art, from [Scryfall](https://scryfall.com): to
play decks of real cards in [Constructed](play-mode.md#constructed), or to
look at, filter and learn from in the set editor.

## Adding one

**File ▸ Add Magic Set…** (also in the set switcher and the command
palette, in both windows) lists Magic's sets on paper, newest first:
search by name, code or year, tick the ones you want, **Add**. A set is
always added whole: every card once (of several printings of a card in the
set, the ordinary one), with its art.

- It is a set of your own from then on, a folder in your sets folder
  (`Documents/MTG Sets`): open, filter, edit, print, export and play it as
  any other, with its own history.
- The cards come first, in seconds; the set can be used at once. The art
  follows in the background (Duskmourn's 276 images, 17 MB, took half a minute
  when we tried). Close the
  dialog, or cancel: open it again to see how far it is or to go on. A
  download cut short goes on when the set is next opened. A set never
  shows up with only some of its cards.
- A set already on your computer isn't downloaded again, and never changed.
- When a set of yours has the code already, the dialog asks for another one
  for the Magic set. The two are never mixed.

## For the cards a deck lacks

A card of a deck that none of the format's sets has is
[a card with only a name](deck-format.md#the-deck). **Find Sets With This
Card…** looks its name up at Scryfall and lists the sets that have it:

- on its row in [Paste Deck List… and Import Deck…](play-mode.md#decks-from-and-to-other-programs);
- in the deck: right-click the card, or under **Checks**, where **Find
  Missing Cards…** (also in the Format menu) does it for all of them.

The sets that have most of the missing cards are first, then regular sets
before Commander decks, promos and boxes (behind **Show more**), then the
newest. The fewest that have them all are ticked. The sets you add join the
format's sets, and the names become their cards at once.

Nothing is sent to Scryfall before you click: then, the names of the cards
looked for. Offline, or when you'd rather not, the card stays a name.

A set belongs to no format. However many formats use it, it is on your
computer once; a format only lists its code. Taking it off a format, or
deleting the format, leaves the set as it is.

## Not shared

**A Magic set can't be shared on GitHub**, by any way the app has:
the cards and art are Wizards of the Coast's, and Scryfall asks that its
data isn't republished. Share is gray on such a set and says why. Nothing
is uploaded even from a folder that has a GitHub repository already, nor
from a duplicate of the set.

A format that uses Magic sets can be shared, as any: its decks go up, the
sets don't. Whoever opens it gets a button to add the same sets from
Scryfall in their own app. When the agent copies a card from a Magic set
into a set of yours, its list of changes says the card is a real one: take
it out before you share that set.

## How it is kept

`set.toml` has the mark by which the app knows such a set:

```toml
[scryfall]
set = "dsk"     # its code at Scryfall
```

and the `copyright` line, "™ & © 2024 Wizards of the Coast", which is drawn
on every card beside its `artist`, as Scryfall asks of those who show a
card's art. The art is Scryfall's `art_crop`, in `card art/`, exactly as it
came; the app draws the card around it in the set's own template. The art
still to come is listed in the set's `.mtg/scryfall-art.json`.

A format's `format.toml` says which of its sets are Magic's, by the code
they have there: `[magic_sets]`, `DSK = "dsk"`.

Every kind of card the app has a [layout](card-format.md) for becomes one:
split, aftermath, flip, adventure, transforming, modal, meld, saga, class,
leveler, planeswalker and battle. A card of another kind is a normal card
with all its text, and the app lists them when the set is added.

Requests keep to [Scryfall's limits](https://scryfall.com/docs/api/rate-limits)
(two card searches a second), name the app, and their answers are kept for a
day (`crates/app/src/magic_set/client.rs`). Scryfall has no part in this
app, and neither has Wizards of the Coast.
