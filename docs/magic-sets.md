# Magic sets

Real Magic sets, with their art, from [Scryfall](https://scryfall.com): to
play decks of real cards in [Constructed](play-mode.md#constructed), or to
look at, filter and learn from in the set editor.

## Adding one

**File ▸ Add Magic Set…** (also in the set switcher and the command
palette, in both windows) lists Magic's sets on paper, newest first:
search by name, code or year, tick the ones you want, **Add**. A set is
always added whole: every card once (of several printings of a card in the
set, the ordinary one). The first import automatically downloads
[shared card data](#shared-card-data); images are separate.

- It is a [read-only original](#originals-and-editable-copies) in
  `Documents/MTG Sets`. Browse, filter, print, export and build decks
  from it. To change the cards themselves, duplicate the set.
- The cards come first; the set can be used at once. When requested, the art
  follows in the background (Duskmourn's 276 images, 17 MB, took half a minute
  when we tried). Close the
  dialog, or cancel: open it again to see how far it is or to go on. A
  download cut short goes on when the set is next opened. A set never
  shows up with only some of its cards.
- A set already on your computer isn't downloaded again, and never changed.
- Its cards keep the collector numbers printed on them: the app numbers only
  sets of your own.
- Its [set symbol](templates.md#set-symbol) comes from Scryfall's icon
  for that set. An older download without a symbol gets one when opened
  in the editor or loaded in Constructed. Existing symbols stay in place.
  If the icon is unavailable, the cards still download. Open the set
  again to retry.
- When a set of yours has the code already, the dialog asks for another one
  for the Magic set. The two are never mixed.

The list shows regular sets by year; **Masters**, **Commander**, **Promos
and Boxes** and **Show All** (tokens, art cards and online-only sets too)
have the others. It is fetched when first shown and kept, so next time it is
there at once, also offline, with its date; one older than a day is fetched
anew, as **Refresh** does.

A set not out yet is marked, with how many of its cards are known. When
Scryfall has more of a set than you got, **Update Set** adds the new cards.
It never changes what you changed, nor brings back a card you took away.
A set from an earlier version of the app gets the numbers printed on its
cards and its ability words in italics the same way.

Several sets come one at a time, the one that comes shown in the status bar.
In Play Mode each is usable as soon as its cards are there; the library's
history records the sets of an import together once they stop coming
("Add 12 sets: …"), or as Play Mode closes.

## Shared card data

Pick a Magic set and choose **Add Set**. The first import downloads
Scryfall's card data once, then adds your set automatically. Sets added
while the download is running wait for it. Even after restarting the
app, new sets use the same local data rather than searching online for
each set. **Download All** and adding a format use the same queue.
**Download later** still saves a collection without starting the import.
Looking up more than 12 missing names also uses the shared download.
Just opening the picker doesn't download the card database.

- **All Cards** covers every printing and language in Scryfall's
  [bulk data](https://scryfall.com/docs/api/bulk-data). **Rulings** is
  included. In **Import options**, uncheck **Art and Oracle tags** to skip Art Tags and Oracle
  Tags. The app streams the compressed files into a local SQLite index
  in its application data folder, not in a set or shared repository.
  At the end of 2026 the full download was about 245 MB, the index about
  970 MB. Allow about 1.8 GB free while building it, plus space for sets
  and any images. The compressed temporary files are removed.
- **Get art after each set** is off by default for catalog imports.
  Use **Get Its Art** on a set to fetch its missing pictures later.
  Images stay in that set, shared by every collection using it.
  The small set icon is separate and optional; it can be filled in later.
- The picker shows the date of the card data and checks for updates at
  most once a day unless you choose **Refresh**. Use **Update** to fetch
  changed files. If a requested set is missing from an older database,
  the app tries newer data automatically. You may close the dialog
  during an import. **Stop download** pauses the batch; **Retry**
  retries the shared download. A failed or canceled update leaves the
  previous data usable. Updating the card data does not
  rewrite any set, accepted card revision, collection or deck.
- Choose the language for new sets in **Import options**. New imports
  keep English Oracle fields and add available printed text
  to the card and each face as [translations](languages.md). A missing
  translation falls back to English. Printed wording may predate errata;
  gameplay checks use the English fields, not display text. A set's
  chosen language doesn't change when you change the import preference.
  Lookups recognize both English and printed names; in Constructed, the
  names printed in the set's language ([languages.md](languages.md#the-sets-language)). Reference fields
  `scryfall_rulings`, `scryfall_oracle_tags` and `scryfall_art_tags` in
  imported card files are matched by Oracle and illustration IDs.

The [format presets](#add-format) and ban lists are bundled separately.

## Originals and editable copies

In Constructed, **View Card**, double-click in Cards overview and Enter
open a downloaded card for inspection. You can still add, move and remove
copies in a deck. The set editor shows **Magic set · Read-only**. The tab
toggle can't unlock it. The app protects the source files separately from
your session, private review threads, deck lists and exports. This
prevents accidental changes; it doesn't lock files against other programs.
Constructed watches an original by its files as the app writes them: a
card file another program saves as a new file (as most editors do) shows
within seconds, one changed in place only once something else of the set
changes, such as an update.

**Duplicate as editable set…** creates a local project with a different
code, its own identity and history. It keeps the source credit, but isn't
the original for updates or deck matching. The copy must have independent
files: replace any links first. A copy can't be shared as a set either.
Use **Create custom collection…** in the copy to review the matching
decks, changed cards and missing references. Create an empty collection
or copy the eligible decks, including their sideboards, under the new
code. The original collection and its decks stay as they were.

New downloads keep a local record of the printing IDs and gameplay fields
from Scryfall, separate from the set. **Verified locally** means the local
cards match that record, not that another computer has connected.
An older installation starts **Not verified**. **Check against Scryfall**
compares it without replacing the cards. If differences are found, review
them first. **Keep Copy and Repair** backs up the old set as an editable
copy and installs the checked card files. Cancel to leave them untouched.
An already verified download works offline. A check or repair needs
Scryfall data; a failed check isn't proof of a match.

Native decks remember [card sources](deck-format.md#card-sources).
A missing, changed or unverified Magic printing in the main deck or
sideboard stops a new game, not editing or saving the deck. Check the
original, then use **Review card changes…** on the deck if its recorded
rules are older. **Accept Current Rules** changes only that deck. Saved
games keep their frozen cards.

## Sets of a format

**New Deck Collection…** and **Edit Format's Sets…** pick a format's sets in the same dialog,
in any mix: **Your Sets**, all on this computer, and **Magic Sets**. What is
picked shows as chips, and the bottom line says what there is to download
(and the room on the disk, when that is short). A new collection's
name is offered after them, to type over. It is made at once:
build decks with the sets that are here while the others come. **Cards overview**
shows how many of the collection's Magic sets are ready, with a progress
bar while they import. Each set's cards appear as soon as they're ready,
without waiting for art or the rest of the collection. The bar disappears
when all the sets are ready. A set that
hasn't come, or whose download was cancelled, is listed as **not
downloaded**, with **Download**, in Edit Format's Sets… and in the Preview of
`format.toml`; so are the Magic sets of a format someone shared with you,
with **Download All**.

## Add Format

In Constructed, choose **New collection +** or right-click a collection
and choose **Edit Format's Sets…**. Under **Add Format**, search for a format,
then **Add**. **View list** shows the set codes, bans and restrictions.
Review the selection and estimated download before **Create Collection** or
**Save**. **Download later** lists the sets without fetching them; use
**Download All** in the Preview of `format.toml` when ready.

The presets cover Standard, Pioneer, Modern, Legacy, Vintage, Pauper,
Commander, Oathbreaker and Arena's Historic, Timeless, Alchemy, Brawl,
Competitive Brawl and Standard Brawl. Extended is a retired snapshot from
July 2013 (Zendikar through Magic 2014), not a rolling four-year format.
For large formats the app picks sets that cover the cards, not every
alternate printing. Whole sets can include cards outside the format.

**Catalog** dates the bundled [Scryfall snapshot](https://scryfall.com/docs/api/bulk-data).
Each row's **App** date is the last change to that preset in the app.
**Wizards B&R** dates the last edit to that format's section of the
[Wizards list](https://magic.wizards.com/en/banned-restricted-list), not
the day a change took effect. Where there's no dated section, it says so.
No network connection is needed to browse formats or check decks.

Card checks use the installed data right away. When an app update brings a
newer catalog, open **format.toml → Update Format…**, choose **Update** next
to the format, review and **Save**. This changes the sets added by the
preset, not separately chosen sets, downloaded files or deck lists.
**Switch** changes to a different format. **Keep sets only** drops the
official checks and leaves the selection. The optional `[official]` table
in `format.toml` stores the preset `id`, the snapshot date last applied
(`updated`) and the Scryfall codes it added (`managed`).

Cards overview, Quick Add and the deck preview flag banned and restricted
cards. Deck **Checks** count the main deck and sideboard together, by
English card name across printings, including cards with only a name.
A banned card triggers a warning at one copy, a restricted card at two.
Cards of Interest don't count toward these limits. Commander-only bans are
labeled separately. These are card checks, not a complete tournament
validator: they don't check commander choice, color identity, or
format-specific deck sizes. Unrecognized custom names have no official ruling.

## For the cards a deck lacks

A card of a deck that none of the format's sets has is
[a card with only a name](deck-format.md#the-deck). **Find Sets With This
Card…** looks its name up at Scryfall and lists the sets that have it:

- on its row in [Paste Deck List… and Import Deck…](play-mode.md#decks-from-and-to-other-programs);
- in the deck: right-click the card, or under **Checks**, where **Find
  Missing Cards…** (also in the Decks menu) does it for all of them.

The sets that have most of the missing cards are first, then regular sets
before Commander decks, promos and boxes (behind **Show more**), then the
newest. The fewest that have them all are ticked. The sets you add join the
format's sets, and the names become their cards at once.

Nothing is sent to Scryfall before you click: then, the names of the cards
looked for. Offline, or when you'd rather not, the card stays a name.

A set belongs to no collection. However many collections use it, it is on your
computer once; a collection's format only lists its code. Taking it off a format, or
deleting the collection, leaves the set as it is.

## Not shared

**A Magic set can't be shared on GitHub**, by any way the app has:
the cards and art are Wizards of the Coast's, and Scryfall asks that its
data isn't republished. Share is gray on such a set and says why. Nothing
is uploaded even from a folder that has a GitHub repository already, nor
from a duplicate of the set.

A collection that uses Magic sets can be shared, as any: its decks go up, the
sets don't. Whoever opens it gets a button to add the same sets from
Scryfall in their own app. When the agent copies a card from a Magic set
into a set of yours, its list of changes says the card is a real one: take
it out before you share that set.

## How it is kept

`set.toml` has the mark by which the app knows such a set:

```toml
[scryfall]
set = "dsk"     # its code at Scryfall
printings = 417 # how many printings it had there when its cards came
written = 3     # how the app wrote its cards
released = "2024-09-27" # the day it came out
```

and each card its `scryfall_id`, the ID of its printing. Cockatrice's own
database has the same one, so a deck exported as `.cod` shows this set's
printing there with nothing to load first. Sets added before the app kept the
IDs get them with **Update Set**, which writes them only where there is none
and leaves your changes; a card you renamed gets none. A copy of a card has
none either.

`set.toml` also has the `copyright` line, "™ & © 2024 Wizards of the Coast", which is drawn
on every card beside its `artist`, as Scryfall asks of those who show a
card's art. The art is Scryfall's `art_crop`, in `card art/`, exactly as it
came; the app draws the card around it in the set's own template. A split
card's two pictures, a Room's among them, come as one image, and each half
gets its own; an adventure's and a flip card's one picture is for both. The art
still to come is listed in the set's `.mtg/scryfall-art.json`.

A collection's `format.toml` says which of its sets are Magic's, by the code
they have there: `[magic_sets]`, `DSK = "dsk"`.

Every kind of card the app has a [layout](card-format.md) for becomes one:
split, aftermath, flip, adventure, transforming, modal, meld, saga, class,
leveler, planeswalker and battle. A card of another kind is a normal card
with all its text, and the app lists them when the set is added.

Requests keep to [Scryfall's limits](https://scryfall.com/docs/api/rate-limits)
(two card searches a second), name the app, and their answers are kept for a
day (`crates/app/src/magic_set/client.rs`). Scryfall has no part in this
app, and neither has Wizards of the Coast.
