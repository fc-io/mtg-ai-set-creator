# Keywords

> The [AI agent](agent.md) can do this for you: ask it to "make a keyword
> for creatures that grow when you gain life", "give Pack a shorter
> reminder" or "translate the set's keywords to Swedish", and it writes
> or updates the keyword files and the cards that use them. The rest of
> this page is for when you want to do it by hand.

A set's own keywords (Pack, Rally, Tidecall…) are files: one TOML file per
keyword in the set's `keywords/` folder. Each says how the keyword is
written on cards and its reminder text, which the app draws after the
keyword on every card that has it. The Keywords page and each file's
Preview show how a keyword looks on a card.

```
my-set/
├── set.toml
├── card/
└── keywords/
    ├── README.md
    ├── pack.toml
    └── monsters/          # subfolders are fine
        └── enrage.toml
```

## The file

`keywords/pack.toml`:

```toml
name = "Pack"
pattern = "Pack {N}"      # how it's written; left out, the name alone
reminder = "When you cast this creature, you may search your library for {N:a} card{N:s} named CARDNAME."
# auto_reminder = false   # don't draw the reminder on the set's cards
# example = "Flying\nPack 2"   # the Preview's example card's rules text
# rules = "Pack N: a note for the agent."   # not shown in the app
```

- `name`: the keyword's name. The file's name doesn't matter (New
  Keyword… names it after the keyword: `letter-of-marque.toml`); its path
  in `keywords/` without `.toml` is the keyword's id (`monsters/enrage`).
- `pattern`: the keyword's words with its parameters in braces: `{N}` a
  number (or X), `{mana}` mana symbols (`{2}{G}`), `{cost}` a cost (mana
  symbols, or words: "Discard a card"), `{text}` anything; a digit tells
  two of a kind apart (`Dormant {N}—{mana}`, `{N2}`).
  A pattern ending with "." (`Scry {N}.`) makes it a keyword action
  ([below](#keyword-actions)).
- `reminder`: without its parentheses; see [Reminder text](#reminder-text).
- `auto_reminder`: `false` and cards don't get the reminder drawn (a card
  can say the same for itself, [card-format.md](card-format.md)).
- `example`: the Preview's example card's rules text ([below](#the-keywords-page-and-the-preview)).
- `rules`: a note on how it works. The app no longer shows or edits it;
  it's kept in the file and the agent's prompt still has it, so older
  files (and the agent's `create_keyword`) keep working.
- `[lang.sv]`: the keyword in Swedish (`name`, `pattern`, `reminder`),
  for cards drawn in Swedish ([languages.md](languages.md#keywords)).
- `example_card` (older files): no longer used; the Preview shows every
  card using the keyword. The app drops it from a file when it next
  writes it.
- Fields the app doesn't know stay (an MSE import's `[mse]` table, below).

## Reminder text

The pattern's parameters are filled in from the card. A placeholder is
`{name}` or `{name:form}`:

| Written | Pack 1 | Pack 2 | |
| --- | --- | --- | --- |
| `{N}` | 1 | 2 | as written |
| `{N:words}`, `{N:Words}` | one, One | two, Two | in words (to ninety-nine) |
| `{N:a}`, `{N:A}` | a, A | two, Two | in words, "a" for one |
| `{N:multiple}` | (nothing) | two | "the top {N:multiple} card{N:s}" |
| `{N:ordinal}`, `{N:Ordinal}` | first | second | |
| `{N:s}` | (nothing) | s | plural s: `counter{N:s}` |
| `{N:mouse\|mice}` | mouse | mice | singular\|plural |
| `{N:\|each of }` | (nothing) | each of | anything that differs for one |

A number that isn't one (X) is plural and written as it is.

- `{cost:+pay }`: for a mana cost the text after `+` then the cost ("pay
  {2}{G}"); a cost in words in lower case, its parts joined with "and"
  ("discard a card", "sacrifice a creature and pay 2 life"). MSE's
  `for_mana_costs`.
- `{text:a}`: the value after "a" or "an" ("an Elf"); `{text:lower}` in
  lower case. Any parameter after the word "a" makes it "an" before a
  vowel (`Sacrifice a {text}` → "Sacrifice an Elf"), as MSE does.
- `{this:creature}`: "this creature" on a creature, the card's own type
  on another permanent ("this land", "this artifact", "this
  enchantment", "this planeswalker", "this battle"), and "that creature"
  on a card that gives the keyword to another (an Aura, Equipment, an
  instant or sorcery); `{this:type}` the card's own type ("this
  artifact", "this spell"); `{this:creature|that}` "that creature" on
  every card that isn't a creature, as MSE's `this_or_that("creature")`
  writes it ([mse.md](mse.md#keywords)); `{This:…}` capitalized.
- `CARDNAME` and `~` are the card's name (older and imported text;
  write `{this:…}` in new reminders). Other braces are mana symbols
  (`{T}`, `{2}`) and stay.

**On cards**: a line of keywords (`Pack 2`, `Flying, Pack 2`: parts
between commas with no `.` or `:`) gets each set keyword's reminder text,
in parentheses and italics, at the end of the line when it's drawn; the
card file keeps the keyword alone. A line with another keyword's reminder
in parentheses gets it after that one (`Toxic 2, Pack 1 (Players dealt …
poison counters.)` is drawn with Pack's reminder after it). Not when the
line has that reminder text already (in any parentheses, in any case),
when every ability on the line is a set keyword drawn this way and the
line has parentheses (the card's own reminder text for them), when the
keyword's `auto_reminder` is `false`, or when the card says
`auto_reminder = false`. The app adds no reminder text for Magic's
own keywords. The `keyword-parameters` lint flags a keyword line where a
set keyword's words start an ability its pattern doesn't match (`Pack`
with no number; [set-format.md](set-format.md#lints)).

## Keyword actions

A keyword whose pattern ends with "." is a keyword action, a sentence
(`Scry {N}.`, `Investigate.`, `Stonecast {N}.`), not an ability. It's
found anywhere in a line, in any case: alone (`Stonecast 4.`), after a
cost (`{T}: Stonecast 3.`) or ending a sentence (`When this creature
enters, if it was kicked, stonecast 3.`, `…, utför Stenkast 3.`). Where
a clause starts, more may follow it (`When it dies, scry 2, then draw a
card.`). Its reminder text is drawn right after its sentence's period,
as Magic prints it: `{T}: Scry 1. (Look at the top card of your
library.)`. Several on a line each get theirs. Not when the line has
that reminder already, when parentheses follow the sentence (the card's
own reminder text), or under the same `auto_reminder` rules as other
keywords. The same goes for cards drawn in another language, with the
keyword's `[lang.sv]` name.

### Once per card

A keyword's reminder text is drawn once per face, as Magic prints it,
for keyword lines and actions alike, in English and in translations. It
goes in the first line that uses the keyword, after its last use in that
line, and later lines get none:

- `Investigate. If this spell was cast from a graveyard, investigate
  twice instead. (Create a Clue token. …)` (Secrets of the Key; Jadelight
  Ranger's "it explores, then it explores again. (Reveal …)").
- A numbered keyword used with different numbers on the face gets X
  for them: `When this creature enters, stonecast 3. Then stonecast 4.
  (… deals X damage to it.)`, as Cryptic Annelid prints "scry 1, then
  scry 2, then scry 3. (To scry X, …)" and Tidings of War "Amass Goblins
  1. If …, amass Goblins 3 instead. (To amass Goblins X, …)". A use with
  the card's own reminder after it doesn't count.
- Different keywords each get theirs, and each face of a double-faced,
  split or adventure card counts for itself, so a back face can repeat
  its front's reminder.
- Reminder text the card writes itself for the first use counts as the
  keyword's: none is added for later uses.

The `keyword-parameters` lint flags a clause that starts with an
action's words but doesn't match its pattern (`Stonecast.` with no
number). In a non-English set, the `keyword-translation` lint flags a
card whose English uses a set keyword its translation doesn't
(`Stenkast 4.` when the keyword has no `[lang.sv]` name), so it would be
drawn with no reminder text ([languages.md](languages.md#keywords)).

## The Keywords page and the Preview

**Set ▸ Keywords…** (or "Set: Keywords…" in the palette, or the set page's
Keywords panel) lists the set's keywords on the left, each with how many
cards use it, and shows the selected one on the right:

- **How it reads**: the keyword with sample values, `Pack 1` and `Pack 2`
  (a mana cost and a cost in words for `{cost}`), its reminder text
  filled in, and an **example card** for each, a 3/3 green creature drawn
  by the real renderer with the reminder text (even when `auto_reminder`
  is off; it says so). With `example`, one card with that rules text.
  When the reminder says `{this:…}`, a land and an Aura with the first
  ability follow, so "this creature", "this land" and "that creature"
  show side by side.
- **The fields**, edited in place: name, how it's written, reminder text,
  whether cards get it and the example's rules text. They save
  themselves half a second after you stop typing, into the file, the
  rest of it (comments, other fields) as it was; the name changes on
  Enter or leaving the field ([Renaming](#renaming)).
- **Parameters**: each with what it takes and each form the reminder
  writes it in, explained with what it writes for the samples (`{N:a}`:
  "a" (Pack 1), "two" (Pack 2)). Then the reminder's **other
  placeholders**: `{this:…}` with what it writes on a creature, a land,
  an Aura and an instant (and that `{this:type}` writes the card's own
  type, "this enchantment" on the Aura), and `CARDNAME`/`~`.
- **Used on 24 cards**, at the end: the set's cards that use it, drawn as
  they are (with the reminder); click one to open it. With none, "No
  cards use Pack yet."

**New keyword** makes `keywords/new-keyword.toml` and shows it. A keyword
file's tab opens on the same view (its **Preview**), with **TOML** and
**History** beside it as for art styles; its edits go into the tab's text.
The set page's **Keywords** panel lists the keywords as a summary: click
one for the page on it, **Keywords page →**, **+ New keyword**.

In the file tree, keyword files have a ✦; `keywords/`'s **+** and its
folders' context menu have **New Keyword…** (and New Folder…). Keyword
files and folders move by drag and drop within `keywords/`, go to the
archive and come back from it, follow the set's history and GitHub sync,
and are watched like every file: an edit outside the app redraws the
cards.

## Renaming

A keyword file renames like other files: **Rename…** in the file tree
(its context menu or the ✎ on its row), or **Keyword: Rename…** in the
palette for the open keyword file or the Keywords page's keyword. The
file name is the keyword's id only; the keyword works under any. When
the name typed isn't the keyword's (`herd` for Pack), the app asks
whether to rename the keyword to Herd too: **Rename File and Keyword**
does both, **Rename File Only** the file.

Renaming the keyword, there or with the **Name** field of the Keywords
page or a Preview (Enter, or leaving the field), changes its `name`, the
same words in its `pattern` (`Pack {N}` → `Herd {N}`) and the set's
cards that use it: in a keyword line each ability that starts with the
old words, in any case, its parameters as they were (`Flying, pack 2` →
`Flying, Herd 2`); in other text the words as the name writes them
("creatures with Pack"), or in lower case before a value ("pack 2"),
never inside the card's own name or another word. The file, the keyword
and the cards are one history step ("Rename keyword Pack to Herd on 24
cards"), which the Timeline undoes; the page and the status bar say
"Renamed Pack to Herd on 24 cards". The agent's `update_keyword` with
`new_name` does the same in its review item.

## Older sets: `[[keywords]]` in set.toml

Before keyword files, a set kept its keywords in `set.toml` as
`[[keywords]]` tables with the same fields. When the app opens such a set,
it moves each into a file in `keywords/` and takes them out of `set.toml`
(the rest of it as it was), in one history commit ("Move the set's
keywords to keywords/"), and says so in the status bar. A keyword with a
file of its name already is dropped from `set.toml`; the file wins.

`set.toml`'s `[[keywords]]` are still read (by the command line too, which
doesn't move them), after the files, so an older set works everywhere
before the app has opened it; nothing writes them any more.

## The agent

The prompt lists each keyword file (how it's written, its reminder text
and rules note), and the agent writes keywords as their pattern says,
leaving the reminder text to the app. Keyword files are in the composer's
`@` picker by name. Two actions write them, listed under the answer
with its other changes ([agent.md](agent.md#applied-changes)):

```json
{"type": "create_keyword", "name": "Swarm", "pattern": "Swarm {N}", "reminder": "Create {N:a} 1/1 green Insect creature token{N:s}.", "rules": "…"}
{"type": "update_keyword", "name": "Swarm", "reminder": "…", "new_name": "Hive"}
```

Reminders use `{this:…}`, never `CARDNAME` or `~`, and a keyword action's
pattern ends with "."; in a set in another language, `create_keyword`
includes `"lang": {"sv": {"name", "reminder"}}`, and one without a name
there gets a warning on its row of the answer's changes.

`create_keyword` writes `keywords/<slug>.toml` (or its `path`, inside
`keywords/`); `update_keyword` finds the file by name or path, changes the
fields given ("" removes one) and keeps the rest of the file. With
`new_name` it renames the keyword on the set's cards too, in the same
review item ([Renaming](#renaming)).

## Magic Set Editor

MSE's custom keywords (`keyword:` blocks in the `set` file) import as
keyword files and export back from them ([mse.md](mse.md#keywords)). An
MSE reminder is a script in MSE's own language; the functions real
keyword packs use are translated both ways (`english_number`,
`english_number_a`, `for_mana_costs`, `this_or_that`, plurals by
`if param1.value == 1 then … else …` and MSE's `(s)` hints). Script beyond
them stays as MSE wrote it, kept in the file's `[mse]` table for export,
and the keyword's reminder isn't drawn (`auto_reminder = false`, with a
warning in the import report).
