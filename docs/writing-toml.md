# Writing cards in TOML

> You don't have to write TOML yourself: the [AI agent](agent.md) can do
> all of it. Ask it to "make a 3-mana green elf that draws a card" or
> "add a Swedish translation" and it writes the file. The rest of this
> page is for when you want to edit a card by hand.

Every card is a TOML file in `card/`, and the app's TOML view (`⌘E`) is
that file's text. This page is for writing and fixing those files by
hand: the bit of TOML a card needs, the mistakes the app catches and what
it says about them. Every field: [card-format.md](card-format.md).

Every example on this page is checked by a test
(`crates/card/tests/writing_toml_doc.rs`): each one parses, and the
messages shown are the app's own.

## TOML in 60 seconds

A card file is lines of `key = value`. Text goes in double quotes:

```toml
name = "Ember Hound"
type_line = "Creature — Elemental Dog"
```

**Several lines of text.** Write `\n` for a line break, or put the text
between three quotes. These two are the same:

```toml
name = "Ember Hound"
rules_text = "Haste\nWhen this creature enters, it deals 1 damage to any target."
```

```toml
name = "Ember Hound"
rules_text = """
Haste
When this creature enters, it deals 1 damage to any target."""
```

A line break right after the opening `"""` is dropped; one before the
closing `"""` is kept, so close it on the last line. A `"` inside text
is written `\"` (`"They call it \"the hound\"."`); inside `"""…"""` it
needs nothing.

**Numbers** have no quotes: `printed_art = 2`. Fields shown on the card,
such as `power`, are text, but take a number too
([Value types](#value-types)).

**Lists** go in square brackets: `printed_art = [1, 3]`,
`archetype = ["WU", "UB"]`.

**Tables** group fields under a heading in brackets. Everything after it,
up to the next heading, belongs to it, so tables go at the end of the
file. `[[double brackets]]` start one more entry of a list of tables:
each `[[faces]]` is one more face.

```toml
name = "Ember Hound"

[lang.sv]
name = "Glödhund"

[[faces]]
name = "Ember Wolf"
```

**Comments** start with `#` and run to the end of the line. Edits in the
app keep them; only the agent rewriting a whole card drops them.

```toml
# A common for the RG deck.
name = "Ember Hound"
mana_cost = "{2}{R}"   # was {1}{R}{R}
```

### Common mistakes

A file that doesn't parse shows its error in the TOML view's toolbar
("TOML error: …") and in the status bar, with the line it is on.

Text without quotes:

```toml
name = "Ember Hound"
rarity = common
```

```text
line 2: string values must be quoted, expected literal string
```

A mana cost without quotes (braces mean something else in TOML):

```toml
name = "Ember Hound"
mana_cost = {2}{R}
```

```text
line 2: unexpected key or value, expected newline, `#`
```

A missing closing quote:

```toml
name = "Ember Hound
mana_cost = "{2}{R}"
```

```text
line 1: invalid basic string, expected `"`
```

A `"` inside text, not written `\"`:

```toml
name = "Ember Hound"
flavor_text = "They call it "the hound"."
```

```text
line 2: unexpected key or value, expected newline, `#`
```

A line break inside `"…"` (use `\n` or `"""…"""`):

```toml
name = "Ember Hound"
rules_text = "Haste
When this creature enters, it deals 1 damage to any target."
```

```text
line 3: key with no value, expected `=`
```

A `"""` never closed:

```toml
name = "Ember Hound"
rules_text = """
Haste
```

```text
line 4: invalid multi-line basic string, expected `"`
```

The same field twice:

```toml
name = "Ember Hound"
name = "Ember Wolf"
```

```text
line 2: duplicate key
```

No `name`, the one field every card needs:

```toml
mana_cost = "{2}{R}"
type_line = "Creature — Elemental Dog"
```

```text
A card needs a `name`, like name = "Serra Angel"
```

## A complete card

```toml
name = "Ember Hound"                    # the only field a card needs
mana_cost = "{2}{R}"                    # symbols in braces
type_line = "Creature — Elemental Dog"  # an em dash before the subtypes
rarity = "common"                       # common, uncommon, rare, mythic, special
rules_text = """
Haste
When this creature enters, it deals 1 damage to any target."""
flavor_text = "It follows the smell of smoke.\n—Kessa, fire warden"
power = "2"
toughness = "2"
art_prompt = "A dog made of glowing embers bounding through a burnt forest at dusk"
art_style = "classic-painterly"         # an id in art styles/; left out, the set's
```

- The frame's colour follows `mana_cost` and `type_line`; `color` sets
  it yourself.
- One ability per line. Text in parentheses is reminder text, drawn in
  italics; other italics go in `<i>…</i>`.
- A last flavour line starting with `—` is the speaker.
- No `art` line: the card shows the image in `card art/` named after it.
- `collector_number` is kept in order by the app; leave it to it.

Every field, and what it does on the card:
[card-format.md](card-format.md#a-card).

## Faces, translations and levels

**Faces.** A card with more than one face sets `layout` and keeps its
first face at the top; each other face is a `[[faces]]` table at the
end ([card-types.md](card-types.md#transform), every layout in
[card-types.md](card-types.md)):

```toml
name = "Delver of Secrets"
layout = "transform"
mana_cost = "{U}"
type_line = "Creature — Human Wizard"
rules_text = "At the beginning of your upkeep, look at the top card of your library. You may reveal that card. If an instant or sorcery card is revealed this way, transform this creature."
power = "1"
toughness = "1"

[[faces]]
name = "Insectile Aberration"
type_line = "Creature — Human Insect"
rules_text = "Flying"
power = "3"
toughness = "2"
```

**Translations.** A `[lang.sv]` table holds the card in another language,
drawn when the set's `language` is `sv`; a face's is `[faces.lang.sv]`,
under its `[[faces]]` ([languages.md](languages.md#translating-a-card)):

```toml
name = "Faerie Scout"
mana_cost = "{1}{U}"
type_line = "Creature — Faerie Scout"
rules_text = "Flying"
power = "1"
toughness = "1"

[lang.sv]
name = "Fespejare"
rules_text = "Flygande"
```

**Levels.** Level up cards and classes write their levels in
`rules_text`, as printed ([card-types.md](card-types.md#leveler),
[Class](card-types.md#class)):

```toml
name = "Student of Warfare"
mana_cost = "{W}"
type_line = "Creature — Human Knight"
rules_text = """
Level up {W} ({W}: Put a level counter on this. Level up only as a sorcery.)
LEVEL 2-6
3/3
First strike
LEVEL 7+
4/4
Double strike"""
power = "1"
toughness = "1"
```

## Your own fields

A field the app doesn't know is kept, but gets an `unknown-field`
warning, since it is most likely a typo. These are yours, and never
flagged:

- `notes`: a note, or a `[notes]` table with keys of your own:

  ```toml
  name = "Ember Hound"
  notes = "Too strong at 3 mana?"
  ```

  ```toml
  name = "Ember Hound"

  [notes]
  design = "The red common for the RG deck."
  playtest = "Won round 2 on its own."
  ```

- any field starting with `x_` or `x-`, text, a number or a table:

  ```toml
  name = "Ember Hound"
  x_designer = "Fredrik"
  x-playtest-wins = 3

  [x_source]
  thread = "forum: red commons"
  ```

- `[mse]`: what a card imported from Magic Set Editor keeps of MSE's own
  fields, written back when you export to MSE
  ([mse.md](mse.md#whats-kept)). Leave it as it is.

They work in `[[faces]]` and `[lang.sv]` tables too. To flag a card for
review, use `flag` and its review thread
([card-format.md](card-format.md#flags)), not a field of your own.

Any other unknown field gets the warning in the card's Commands sidebar
(`⌘⇧K`) and in Issues. When it is close to a field the app knows, the
warning says which, and its **Fix** renames the key, keeping its value
and comments (Issues' **Fix all** does every card at once):

```toml
name = "Ember Hound"
rules_txt = "Haste"
watermark = "phoenix"
```

```text
Unknown field `rules_txt`. Did you mean `rules_text`?
Unknown field `watermark`: the app ignores it.
```

Rename `watermark` to `x_watermark` (or put it in `[notes]`) and the
warning goes. More: [card-format.md](card-format.md#unknown-fields).

## Value types

Most fields are text in quotes. Some take what people write anyway:

```toml
name = "Ember Hound"
power = 2                # the same as "2"; "*" needs quotes
toughness = 2
collector_number = 7     # the same as "7"; "7a" needs quotes
lore = "world"           # one page, the same as ["world"]
printed_art = 2          # one version, the same as [2]
```

`loyalty`, `defense` and `strength` take a number too, and `archetype` one colour
pair (`archetype = "RG"`). `art_prompt` takes a list too, for several
ideas for the art; the first is the default, and the sidebar's Generate
art offers the others ([card-format.md](card-format.md#art-prompts)):

```toml
name = "Ember Hound"
art_prompt = [
  "A dog made of glowing embers bounding through a burnt forest at dusk",
  "Close on the hound's head, sparks trailing from its jaws",
]
```

A value of the wrong kind says which field, what it found and what it
wants, with its line:

```toml
name = "Ember Hound"
mana_cost = 3
```

```text
line 2: `mana_cost` should be text in quotes, like "{2}{W}", found the number 3
```

Every field's kind: [card-format.md](card-format.md#value-types).

## Editing in the app

- **The TOML view.** `⌘E` switches a card tab between Preview and TOML;
  a new card (`⌘N`) opens in the TOML view. The preview follows the text
  as you type.
- **Autocomplete.** In a card file, type `rar` and press Enter to insert
  `rarity = `, then type `my` and press Enter for `"mythic"`. Inside
  quotes, suggestions keep the quotes you already have. For `type_line`,
  complete one word at a time: `Legendary Cr` suggests Creature, and
  `Creature — Dr` suggests Dragon. The editor knows the set's
  [custom types](card-types.md#custom-card-types) and their counter fields.
  Press Ctrl+Space to see choices, ↑/↓ to select, Enter to accept or Esc to
  dismiss. Suggestions run locally, without AI.
- **No saving.** Changes save themselves half a second after you stop
  typing (and when you switch tabs, close or quit).
- **Errors.** A TOML error shows in the toolbar and the status bar, the
  tab title turns red and Issues names the card. The text is saved as it
  is; the preview and the lints keep the last version that parsed until
  you fix it ([card-format.md](card-format.md#invalid-files)).
- **History.** A card tab's History view has its earlier versions, with
  what changed; **Restore this version** brings one back
  ([features.md](features.md)).
- **Other editors.** The files are plain text: edit them in any editor,
  and the open set follows the change.
