# Set projects and the card format

> The [AI agent](agent.md) writes cards in this format for you: ask it
> to "make a 3-mana green elf that draws a card" or "turn this into a
> double-faced card", and it writes the file. The rest of this page is
> for when you want to edit a card by hand.

A set project is a folder:

```
my-set/
├── set.toml          # the set's metadata
├── card/             # one card per file
│   ├── serra_angel.toml
│   └── …
├── card art/         # images named after the cards (see "Art versions")
├── print runs/       # physical cards on sheets (docs/print-runs.md)
├── boosters/         # boosters collated from the print runs
├── lore/             # Markdown about the set's world (docs/lore.md),
│                     #   creature types/ a page per creature type
├── reviews/          # review threads, a file per comment ("Review threads")
    ├── serra_angel.png
    └── Serra Angel – 2.png # another version of its art
```

Every `.toml` file in `card/`, or in a subfolder of it at any depth
(`card/red/serra_angel.toml`), is one card. File names don't matter to the
app (the agent names new files after the card, `serra_angel.toml`), and
files and folders starting with `.` are ignored. Every folder can have
subfolders ([Subfolders](#subfolders)).

### Older folder names

Sets made before the rename have `cards/` and `art/` instead. They keep
working: the app, the CLI, the agent, printing and exports use whichever
folder a set has (the new name when both exist), and art paths such as
`art = "art/serra_angel.png"` stay valid. The command palette's **Rename
Folders to card/ and card art/** (shown only for such a set) renames them
and points every card's `art` and `card_image` at `card art/`; the names
live in one place, `card::folders`. A path with a space needs quotes in a
shell: `card-render my-set out --art "card art/serra_angel-2.png" serra_angel`.

### Subfolders

Every content folder (`card/`, `card art/`, `lore/`, `print runs/`,
`boosters/`, `art styles/`, `template/cards/`) can have subfolders, at any
depth, and everything reads them as if their files were in the folder
itself: the overview's counts and lints, filters, numbering, search,
printing, exports, Cockatrice and the agent. Hidden folders (`.x/`) are
left out. The rules:

- **Cards** are named by their **id** where other files refer to them
  (print runs, booster files, `runs`/`boosters` CLIs, the agent): the
  file name without `.toml` (`bolt` for `card/bolt.toml` and for
  `card/red/bolt.toml`) while no other card file in `card/` or its
  subfolders has that name. When several do, each goes by its path in
  `card/` without `.toml` (`red/bolt`, `blue/bolt`) and a plain `bolt` in a
  print file is **ambiguous**: its check says "Ambiguous" with the ids to
  write instead, and printing skips it (a card directly in `card/` keeps
  the plain name). A reference by path (`red/bolt`) finds the card too.
  New cards get a file name no card has in any subfolder. The agent sees
  and writes cards by their path in `card/` (`red/bolt.toml`); a plain
  name finds a card in a subfolder when it is unique. Its new cards go in
  the subfolder the request targets (the open card's, or one named as
  `@card/red/`; [agent.md](agent.md)). Folder names with
  spaces can't be part of an id (print lines are split at spaces), so
  keep file names unique there.
- **Art** matches cards by name in `card art/` and all its subfolders
  ([Art versions](#art-versions)); versions are numbered across them
  (`card art/red/bolt.png` is 1, `card art/old/bolt-2.png` 2), and a new
  version goes beside the lowest one. A card in `card/red/` without art
  gets its first version in `card art/red/` when that folder exists.
- **Print runs and booster files** go by their path in their folder
  without `.toml`: `print runs/events/draft.toml` is the run
  `events/draft`, as booster files' `[sources]` name it. Its PDF is
  `…-run-events-draft-a4.pdf`.
- **Art styles**: a style's id is its path in `art styles/` without
  `.toml` (`ukiyo/night`), what `art_style` names
  ([art-styles.md](art-styles.md#the-folder)).
- **Lore pages**: a page's id is its path in `lore/` (`characters/keiga`),
  as before ([lore.md](lore.md#the-folder)).
- **Keywords**: one file per keyword in `keywords/`, in subfolders too
  (`keywords/monsters/enrage.toml`); the keyword goes by its `name`
  ([keywords.md](keywords.md)).
- **Part overrides** in `template/cards/` subfolders apply as those
  directly in it ([templates.md](templates.md)).

**Moving.** The file tree makes folders (right-click a folder ▸ New
Folder…, or the "+" menu on `card/`, `lore/` and `keywords/`), renames them, archives
them (all their files as one archive entry, which restores together; the
cards in it leave the print runs, as an archived card does) and moves
files and folders by drag and drop. A file moves only within its own
content folder: a card can't go into `card art/`, a print run not into
`boosters/` (the tree says why). After a move every reference follows:
print files' card ids (only when the card had to go by its path), booster
files' run names, cards' `art` and `card_image` paths, `lore` entries and
`art_style` (and `set.toml`'s). Each move is one history commit ("Move
card/bolt.toml to card/red/bolt.toml"), so History restores it.

## `print runs/` and `boosters/`

Print runs, one file each in `print runs/`: physical cards on sheets (a
rare sheet, commons A and B, basic lands, 4 of every card, a cube pool)
times a number of sheets; and booster files in `boosters/`: boosters
collated from those runs (24 Play Boosters, sealed per player), each copy
used once. Each file has its print settings (paper, bleed, backs) and the
print generated from it. Sets start with none; File ▸ Print… (`⌥⇧⌘P`) prints
them, or every card once. Format, collation and the tabs: [print-runs.md](print-runs.md).
A set from before has its `print/` files (and `pickorder.toml`) moved to
the two folders when it opens.

## `set.toml`

```toml
name = "Sample Set"
code = "SMP"            # on the collector line
description = "Classic cards to try the editor on."
art_style = "classic-painterly"  # the default art style for generated art: an id in art styles/ (docs/art-styles.md), or the style as text
```

All fields are optional; unknown fields are kept. A set can also have
targets (size, rarities, colors, curve, creature share), draft
archetypes (see [set-format.md](set-format.md)); its own keywords are
files in `keywords/` ([keywords.md](keywords.md)).

### Set symbols

A set's symbol is `template/set-symbol/symbol.svg`; without one, cards
show a cut gem per rarity ([templates.md](templates.md#set-symbol)).
`set.toml` can still name another, `symbol = "symbols/alt.svg"`, which
then wins; an older set's `symbol = "symbol.svg"` for a file in the
set's folder moves into the template when the app opens it.

The set symbol (the template's, `set.toml`'s `symbol`, or a card's `set_symbol`) is an SVG drawn as a
silhouette: its shape filled with the rarity's colors inside an outline
(the template's `[set_symbol.rarity]`), whatever colors the SVG has.
Parts with `class="outline"` are drawn in the outline's color instead of
filled: lines inside the symbol. Magic Set Editor's symbols import this
way ([mse.md](mse.md#the-set-symbol)).

## A card

```toml
name = "Serra Angel"
mana_cost = "{3}{W}{W}"
color = "white"
border = "black"
type_line = "Creature — Angel"
rarity = "uncommon"
collector_number = "002"
art_prompt = "A radiant armored angel with vast white wings descending through golden clouds"
artist = "Placeholder"
rules_text = "Flying\nVigilance"
flavor_text = "Born with wings of light and a sword of faith, this angel embodies the virtues of the Serra."
power = "4"
toughness = "4"
```

| Field | Card part | Notes |
| --- | --- | --- |
| `name` | Title bar | **Required.** |
| `mana_cost` | Mana symbols, top right | Symbols in braces: `{2}{W}{U}`, `{X}{R}`, hybrids `{G/W}` and `{2/W}`, Phyrexian `{W/P}` and `{G/U/P}`, colorless `{C}`, snow `{S}`. Rules text also knows `{T}`, `{Q}` and `{E}`. |
| `color` | Frame color | `white`, `blue`, `black`, `red`, `green`, `multicolor` (or `gold`), `colorless`, `artifact`, `land`; or several, in Magic Set Editor's words: `blue, red` (a hybrid frame, blue on the left), `blue, red, multicolor` (gold with pinlines from blue to red), `green, white, blue` (three bands; up to five colors), `land, green` (a land tinted green), `land, white, blue`, `land, multicolor` (tinted gold), `artifact, blue` (an artifact frame with blue plates and pinlines; `artifact, blue, red` blends them, `artifact, blue, red, multicolor` makes them gold). Colors are drawn in the order written; `reversed` turns them round. Add `vertical` (top to bottom), `radial` (round the card) or `overlay` (two colors laid over each other) to change how they blend ([templates.md](templates.md#colors-lands-and-artifacts)). Left out, it follows the mana cost and type line: lands get the land frame tinted by the mana they make, two colors gold with their pinlines (hybrid when every colored symbol is a hybrid), three or more plain gold, colorless artifacts the artifact frame. A costless back face takes the front's. |
| `border` | Outer border | `black` (default), `white`, `silver`, `borderless` (the frame runs to the card's edge and the art to the frame's sides). |
| `frame_effect` | Frame effect | `nyx` (a starry night sky in the frame, as on Theros's enchantment creatures), `snow` (frost over the frame, the plates and text box white, as on Kaldheim's snow cards), `devoid` (the art showing through the frame, with cream bands and see-through plates and text box, as on Battle for Zendikar's devoid cards and colorless Eldrazi) or `none`. Left out, it follows the card: `devoid` for a card whose rules text has a line starting with Devoid, or with a colorless frame; `snow` for a snow card; `nyx` for an enchantment creature or enchantment artifact ([templates.md](templates.md#frame-effects)). |
| `type_line` | Type line | Supertypes, types, an em dash, subtypes: `Legendary Creature — Dragon Wizard`. Legendary cards get a crown over the title bar. |
| `rarity` | Set symbol color | `common` (black), `uncommon` (silver), `rare` (gold), `mythic` (orange-red), `special` (purple). Default `common`. |
| `set_symbol` | Set symbol | A path ending in `.svg` draws that symbol on this card instead of the set's `symbol`. |
| `collector_number` | Bottom line | A string or a number. The app keeps it in order by itself ([set-format.md](set-format.md#collector-numbers)). |
| `scryfall_id` | — | A real card's: the ID of its printing at Scryfall, for [Cockatrice](development.md#card-ids-for-cockatrice). The app writes it in [Magic sets](magic-sets.md#how-it-is-kept); in a set of your own it does nothing. A melded card's own is on its `[[faces]]`. |
| `art` | Art box | Image path relative to the project folder (PNG, JPEG, WebP, GIF). Usually left out: the card shows the image in `card art/` named after it (["Art versions"](#art-versions)); set it to show another version, or any image (it always wins). A missing file, or no matching image, shows `art_prompt` instead. |
| `printed_art` | — | The art versions printed, by number: `[1, 3]`. A card's copies cycle through them in the PDF and the print preview (4 copies: v1, v3, v1, v3). One number works too: `printed_art = 2`. Left out, only the art shown is printed. |
| `card_image` | The whole card | A finished card image (a scan, an MSE or Card Conjurer export), relative to the project folder. When set, the renderer shows it scaled to the card's size (744 × 1039, rounded corners) instead of drawing a frame, and exports it as the card; use it for frames we don't draw (showcase frames, flip cards). `art` stays the art window's picture. A missing file falls back to the drawn card outside the editor. In a card tab, **Original** shows the file and **Preview** draws the editable card. See [card rendering](card-rendering.md). |
| `art_prompt` | — | What an image generator should draw for `art`: one prompt, or a list of them, the first the default ([Art prompts](#art-prompts)). |
| `art_style` | — | The art style its generated art is drawn in: an id in `art styles/` (`"ukiyo-e"`); left out, the set's. In a `[[faces]]` table, that face's (left out, the card's). Set by the sidebar's Style ▾ ([art-styles.md](art-styles.md)). |
| `artist` | Bottom line | `Illus. <artist>`. |
| `rules_text` | Text box | One paragraph per line. Symbols in braces (`{T}: Add {G}.`) render as mana symbols. A paragraph starting with a loyalty cost (`+2:`, `−1:`, `0:`) gets a loyalty badge. Text in parentheses is reminder text, in italics; other italics go in `<i>…</i>` ([Italics](#italics)). |
| `auto_reminder` | — | `false`: no reminder text drawn after the set's keywords on this card ([keywords.md](keywords.md#reminder-text)). Left out, each keyword's own `auto_reminder` says. |
| `flavor_text` | Text box, italic | Under a rule, after the rules text. A last line starting with a dash (`—Name`; `-` and `–` become `—`) is the attribution, on the quote's next line, as printed. |
| `power`, `toughness` | P/T box, bottom right | Strings or numbers; `*` works. The box shows when either is set. |
| `loyalty` | Loyalty box, bottom right | For planeswalkers; replaces the P/T box. |
| `defense` | Defense shield, bottom right | For battles. |
| `galder`, `durability`, … | Starting counter, bottom right | Use the field and minimum from the [custom type](card-types.md#custom-card-types). A [Rune](card-types.md#rune) uses `galder` (at least 1). |
| `layout` | The whole card | `normal`, `planeswalker`, `token`, `saga`, `adventure`, `transform`, `modal_dfc`, `split` (or `aftermath`, `fuse`), `flip`, `meld`, `class`, `leveler` or `battle` ([Layouts and faces](#layouts-and-faces)). Left out, a type line with Token, Saga, Battle or Class picks that layout, else rules text with a `Level up` line followed by `LEVEL 2-6` lines picks `leveler`, else `normal`. |
| `split_kind` | — | A split card's kind: `aftermath` or `fuse` (or `plain`). Left out, `layout = "aftermath"` or `"fuse"` says, else the halves' text: a second half starting with "Aftermath", or a line starting with "Fuse" ([Split cards](#split-cards)). |
| `meld_with`, `melds_into` | — | A meld card's partner and the card the two meld into ([Meld cards](#meld-cards)). |
| `[[faces]]` | The other faces | A double-faced card's back, a split card's right half, an adventure ([Layouts and faces](#layouts-and-faces)). |
| `parts` | — | A table: which version of each per-card template part override to show, `[parts]` `landsymbol = 2`. Left out, a part shows its lowest version. The overrides are images in `template/cards/` named `<part>-<Card Name>[-N].<ext>`, matched to the card by name as art is ([templates.md](templates.md#per-card-overrides)). |
| `lore` | — | The lore pages the card is about, as ids (paths inside `lore/` without `.md`): `["characters/keiga"]` or `"world"` ([lore.md](lore.md)). The pages for its creature types (`lore/creature types/`) need no entry: they go by its type line ([lore.md](lore.md#creature-types)). |
| `archetype` | — | The draft archetypes the card is for, as color pairs: `["WU"]` or `"WU"` ([set-format.md](set-format.md)). |
| `[lang.sv]` | Title, type line, text box | The card in another language: `name`, `type_line`, `rules_text`, `flavor_text`, each optional, drawn when the set's `language` is that one (`sv`); left out, the type line is translated by the dictionary and the rest is the English. A face's is `[faces.lang.sv]` under its `[[faces]]`. The English fields stay the card ([languages.md](languages.md)). |
| `flag` | — | Flagged for later review: `flag = true` (`false` or left out: not flagged). What to look at is the first comment of the card's review thread ([Review threads](#review-threads)); a note in the field from an older version (`flag = "Too strong?"`) is moved there ([Flags](#flags)). The whole card's, never a face's. |

How to write these in TOML, with the mistakes the app catches:
[writing-toml.md](writing-toml.md).

Multi-line text can use TOML's multi-line strings:

```toml
rules_text = """
+2: Look at the top card of target player's library.
0: Draw three cards, then put two cards from your hand on top of your library in any order."""
```

### A card's colors

A card's colors are its mana cost's (a hybrid symbol counts both). When
the cost gives none (`{0}`, `{4}`, no cost at all), the first of these
that names a color does:

1. The card's `color`: `color = "red"` makes a `{0}` creature red, as a
   color indicator does on a printed card; `blue, red` and `blue, red,
   multicolor` are both colors, and `artifact, blue` is a blue artifact.
   A frame that names no color gives none: `artifact`, `colorless`,
   `land`, or `multicolor` alone, which doesn't say which (write `red,
   white, multicolor`).
2. A sentence of its rules text: "This card is red.", "This creature is
   white and blue.", "Transguild Courier is all colors." (its name, `~`
   or this card, spell, creature, …). One with a condition ("is red as
   long as …") doesn't count.

A cost with colors always wins: `color` then only changes the frame, and
a card with Devoid counts as its cost's colors. A land has no color, and
the colors in `land, green` are the tint of the mana it makes, unless it
is a land creature (Dryad Arbor is green); `color = "green"` makes any
land green. The goals and the color bar count every land under Land all
the same. A split or adventure card has both halves' colors; any other
card its front's: a back face never gives its front a color, as in
Magic's rules.

Everything that means a card's color goes by this: the filters, the set's
goals and numbers, collector numbers (where `color` comes first,
[set-format.md](set-format.md#collector-numbers)), checks, decks and
drafts, the agent, and Cockatrice's `<color>`. What means its cost (mana
symbols, the lands Suggest Lands gives) reads the cost alone. A real card
from Scryfall whose cost doesn't tell its colors (Ancestral Vision,
Slaughter Pact) gets them in `color` when a Magic set is made. In code:
`Card::colors` (`crates/card/src/card_colors.rs`).

### Art prompts

`art_prompt` says what the art shows, for the image model (in English,
content only: [art.md](art.md#content-not-style)). A card may
keep several ideas for its art as a list; the first is the default:

```toml
art_prompt = [
  "A knight in plate holding a gate at dawn as raiders climb the road",
  "The gate from above, the knight small among the raiders",
]
```

The sidebar's Generate art and Generate 4 then show **Prompt: 1 · A
knight in plate holding… (default) ▾** beside the style menu, to draw from
another one ([art.md](art.md#several-art-prompts)); with one prompt there is no
menu. Everything else uses the first: Draw All Art in a Style, Art for
Cards Without Art, `generate-art` without `--prompt`
([cli.md](cli.md#generate-art)), the placeholder drawn when there is no
art, and the exports. The art lints check every prompt and name the one
("Art prompt 2 has style words…"); a blank one in a list is a
`missing-art-prompt`. A list of one is written back as text. A
`[[faces]]` table has its own `art_prompt`, text or a list. In code:
`card::art_prompts`.

### Italics

Rules text in parentheses is drawn in italics by itself (reminder text).
Anything else in italics goes between `<i>` and `</i>`, as an ability
word is printed:

```toml
rules_text = "<i>Landfall</i> — Whenever a land you control enters, you gain 1 life."
```

Only `<i>` and `</i>` are tags; any other `<` is text. To write a literal
`<i>`, put a backslash before it: `\<i>`. The `ability-word` lint
suggests the tags for a line that starts with an ability word written
without them (`Landfall — …`), with a fix. Exports with no italics
(Cockatrice) drop the tags; Magic Set Editor gets them as its `<i>`
([mse.md](mse.md)).

### Layouts and faces

Most cards have one face and need no `layout`. Cards with more faces
keep the first face in the top-level fields (the front of a
double-faced card, the left half of a split card, the creature of an
adventure) and the others in `[[faces]]` tables at the end of the file,
each with its own `name`, `mana_cost`, `color`, `type_line`,
`rules_text`, `flavor_text`, `power`/`toughness`, `loyalty`, `defense`, `galder`,
`art`, `printed_art`, `art_prompt`, `art_style` and `artist`, its own part
override versions in a `[faces.parts]` table under it and its
translations in `[faces.lang.sv]` ([languages.md](languages.md)). The card's
rarity, border, set symbol, collector number, artist and archetypes are
shared. Unknown fields in a face are kept, as at the top level. The
model is `card::faces`; edits to one face's lines (the sidebar's, the
agent's `set_fields`) are `card::face_edit`.

In a card tab, the sidebar's **Face** switcher (Front / Back, or the
faces' names) picks the face its art versions, Generate art, print
toggles, delete buttons and card parts work on; on a double-faced card
it follows the preview's Flip. Their edits go in that face's table and
change only their own lines.

```toml
name = "Delver of Secrets"
layout = "transform"
mana_cost = "{U}"
type_line = "Creature — Human Wizard"
rarity = "common"
rules_text = "At the beginning of your upkeep, look at the top card of your library. …"
power = "1"
toughness = "1"

[[faces]]
name = "Insectile Aberration"
type_line = "Creature — Human Insect"
rules_text = "Flying"
power = "3"
toughness = "2"
```

| `layout` | Faces | Drawn as |
| --- | --- | --- |
| `normal` | 1 | The M15 frame (planeswalkers get theirs). |
| `planeswalker` | 1 | Use the planeswalker frame on this card without changing its type (the short or the tall one, by how much text fits: [Planeswalker](card-types.md#planeswalker)). Lines starting with `−1:`, `+1:` or `0:` get a badge on the left. A [custom shield counter](card-types.md#rune) uses the starting loyalty shield. |
| `token` | 1 | A token as printed: the art fills the frame inside the border, the name in small caps centered on a full-width plate (dark on black tokens), its rules centered on a see-through text box over the art; with no rules text the type line sits at the bottom. Picked by a type line with "Token" (`Token Creature — Soldier`). |
| `saga` | 1 | Chapter rows down the left (`I — …`, `II, III — …` lines get a light hexagon badge with the numeral, on a ribbon down the frame's edge, the chapters ruled apart), the art on the right half. Picked by the Saga subtype. |
| `adventure` | 2 | The creature, with the adventure (the second face: name, cost, type line, text) on a book page on the left of the text box, its name and type line in white on bars in the frame's darker color, as printed. One art, the creature's. |
| `transform` | 2 | Two sides, as printed since March of the Machine: the front with a circled triangle by the name and the back's P/T at the right of its text box, the back (a second image) with the triangle pointing down at the right of its title. A costless back takes the front's color unless it sets `color` or is a land, and shows a color indicator by its type line. |
| `modal_dfc` | 2 | Two sides with a triangle mark in a tab left of the name and, at the bottom left of the text box, a pointed banner naming the other side's card type with its cost (or, for a land, its mana ability): dark on the front, light on the back. |
| `split` | 2 | Both halves one above the other, each turned sideways (turn the card clockwise to read them), with one border and one collector line along the bottom ([Split cards](#split-cards)). An aftermath's second half is turned on the bottom half; a fuse card gets a fuse bar. |
| `flip` | 2 | Kamigawa's flip cards: the first face at the top (name, text, type line with its P/T), the art in the middle, the second face upside down at the bottom. One art, the first face's. **⇋ Flip** turns the card upside down. |
| `meld` | 1–2 | A double-faced card that melds with another ([Meld cards](#meld-cards)): its front with a circled triangle mark, and as its back its half of the melded card. |
| `class` | 1 | The art on the left, the text on the right: the first level's text at the top, then each `{2}{G}: Level 2` line as a light bar with its cost and `Level 2`, and that level's text under it. Picked by the Class subtype. |
| `leveler` | 1 | A level up card ([Leveler cards](#leveler-cards)): the text box in bands, the card's own text with its P/T first, then each `LEVEL 2-6` level with its badge, abilities and P/T. Picked by rules text with a `Level up` line followed by `LEVEL` lines. |
| `battle` | 1–2 | A horizontal card, turned sideways on the printed card: the art fills the frame, the title, type line and text box are over it, its `defense` is in a spiked shield at the bottom right corner and the back's P/T at the text box's right; the collector line runs along the bottom of the card turned upright; a second face is the back it transforms into, drawn as a transform card's back. Picked by a type line with "Battle". |

Each face that is a side of its own (double-faced cards and battles) is
a separate image: the card tab's preview shows both side by side when
they fit, else one with a **⇋ Flip** button (and `⌘⇧F`, Card ▸ Show
Back / Front Side, the sidebar's Show back side) to show the back
([features.md](features.md#cards-preview-and-rendering)); exports write the back as
`export/images/<back face>.png`, or as `<card>-<back face>.png` when
another image of the set would have that name (two cards transforming
into faces of the same name, or a card named as another's back). A flip card has one side; Flip turns
its preview upside down. Case and prototype cards aren't drawn
yet: a `layout` this app doesn't know is drawn as `normal` and linted
(`layout-unknown`).

#### Leveler cards

Rise of the Eldrazi's level up cards are written as their Oracle text,
so a card copied from Scryfall works as it is: the card's own text with
its `Level up` line, then for each level a `LEVEL 2-6` (or `LEVEL 7+`)
line, a line with that level's P/T and that level's abilities. The
top-level `power` and `toughness` are the card's P/T before any level
(`card::leveler`).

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

It is drawn as printed M15 levelers are, its text box in fixed bands:
the card's own text with its P/T box at the right, then one band per
level, each a little darker in the frame's color, with a `LEVEL 2-6`
badge at the left (the frame's P/T box, pointed), the level's abilities
and its own P/T box, the badge and P/T box shaded with their band; there
is no P/T box in the corner
([templates.md](templates.md#leveler-bands-and-badges)). Two levels is
usual; one, three or more share the text box in the same proportions.
The text is at one size for every band, as large as fits (less text is
set larger, as printed), and a band whose text needs more room than its
share at a small size takes it from the others. A level without a P/T
line has no P/T box.

#### Split cards

`layout = "split"` cards are drawn as one card with one border and one
collector line (the artists of both halves, joined with `&` when they
differ). Three kinds (`Card::split_kind`):

- **plain**: the halves side by side on the card turned sideways, so
  one above the other on the upright card, the collector line along its
  bottom, as printed (Fire // Ice);
- **aftermath** (`layout = "aftermath"`, `split_kind = "aftermath"`, or
  a second half whose text starts with "Aftermath"): the first half
  upright on the top of the card, the second turned a quarter on the
  bottom, read with the card turned **counter-clockwise** (its name at
  the top right, reading down; Destined // Lead);
- **fuse** (`layout = "fuse"`, `split_kind = "fuse"`, or a half with a
  line starting with "Fuse"): as plain, with a light bar along the long
  side saying "Fuse"; the halves' own `Fuse …` lines aren't drawn, since
  the bar says it (Turn // Burn).

#### Meld cards

Two meld cards each have a front of their own and a back that is half
of a third card, the melded one. Each is a card file with `layout =
"meld"` and `meld_with` naming the other; the melded card is a
`[[faces]]` of one of them (its back is the top half), and the other
names it in `melds_into` (its back is the bottom half):

```toml
# card/gisela_the_broken_blade.toml
name = "Gisela, the Broken Blade"
layout = "meld"
meld_with = "Bruna, the Fading Light"
# …
[[faces]]
name = "Brisela, Voice of Nightmares"
type_line = "Legendary Creature — Eldrazi Angel"
# …

# card/bruna_the_fading_light.toml
name = "Bruna, the Fading Light"
layout = "meld"
meld_with = "Gisela, the Broken Blade"
melds_into = "Brisela, Voice of Nightmares"
```

Each back is the melded card drawn as a transform card's back, twice
the size, across the two cards laid sideways one above the other: this
card's half of it, turned as a split card is. The melded card isn't a
card of its own (it's not counted, picked or printed apart), and its art
matches its name like any face's (`card art/brisela_voice_of_nightmares.jpg`).
With no melded card in the set, the back is a blank one named after
`melds_into`. Lints: `meld-with-missing`, `melds-into-missing`.

**Backs** of transform cards, modal double-faced cards, battles and meld
cards are drawn as printed: the frame in its color, the title and type
plates and the P/T box in the frame's darker color with white text, the
text box a little darker (a modal double-faced card's back's less so,
as printed; the template's `[faces.night]`;
[templates.md](templates.md#faces)).

**Art.** A face's art matches its own name, by the same rules as a
card's ([Art versions](#art-versions)): `card art/insectile_aberration.png`
is the back of Delver of Secrets, `card art/ice.png` the right half of Fire
// Ice. Every face of a double-faced, split or meld card wants art (each gets a
`no-art` lint and its own `art_prompt`; a meld card's melded face too);
an adventure, a flip card, a class, a saga and a token have one art, the
card's. The art versions sidebar and
`generate-art` work on the front; `generate-art --face 2` draws a back
or right half.

**Lints** run on every face; a later face's findings start with its
name ("Ice: …"), and their Fix buttons edit that face's `[[faces]]`
table only (a fix that would change a field the face takes from the
front, such as `rarity`, isn't offered). Layout lints: `layout-unknown`,
`faces-missing` (a two-face layout with one face), `faces-extra`,
`face-name-missing`, `defense-missing`, `defense-non-battle`,
`meld-with-missing`, `melds-into-missing`.

**Counting** (the overview's numbers and the set's goals): a card counts
once, as its front face's type (an adventure is a creature; an MDFC
with a land back is a spell, not a land). Its colors are as
[above](#a-cards-colors); its mana value
is its front's, or the halves' sum for a split card, as the rules say.

**Printing**: a double-faced card's back is printed on the back of its
front when `[print] backs = true` (each back page shows the backs at the
mirrored places, so duplex printing lines them up), else as a card of
its own right after each copy of the front ([print-runs.md](print-runs.md#the-pdf)).

**Cockatrice**: a double-faced card is one `<card>` per side, linked
with `<related attach="transform">` and the back marked `<side>back</side>`;
a split, adventure or flip card is one card named `Fire // Ice` with its
faces' costs, types and texts joined; tokens get `<token>1</token>`.

### Art versions

Art matches cards by name. Every image in `card art/` or any subfolder of
it (PNG, JPEG, WebP or GIF; hidden folders left out) whose name matches a
card's name is a version of that card's art, with a number from its
suffix ([Subfolders](#subfolders)):

```
card art/serra_angel.png        # version 1 (no suffix, or -1)
card art/Serra Angel – 2.png    # version 2: any dash, spaces or not
card art/SERRA ANGEL—3.jpg      # version 3, in any image format
```

A name and a file name (without its extension) match when their keys are
equal. The key:

1. **Split off a version suffix**: a dash at the end followed by digits,
   with or without spaces (or `_`) around the dash. Any dash counts,
   since nobody keeps to one: hyphen-minus `-`, hyphen `‐`, non-breaking
   hyphen `‑`, figure dash `‒`, en dash `–`, em dash `—`, horizontal bar
   `―`, minus sign `−`, small em dash `﹘`, small hyphen `﹣` and
   fullwidth hyphen `－`. `Serra Angel – 2`, `serra_angel-2`,
   `Serra Angel—3` and `Serra Angel -10` all have one. Without one the
   file is version 1. Digits without a dash before them (`Serra Angel 2`)
   aren't a suffix, nor is a dash with nothing before it (`-3`), nor
   `-0`. `-1` is version 1 written out; leading zeros are ignored
   (`-02` is 2).
2. **Normalize what's left**: accented letters become their plain ones
   as in card file names (`ä` → `a`, `ö` → `o`, `ß` → `ss`, `Æ` →
   `AE`), `_` counts as a space (so snake_case files like
   `jace_the_mind_sculptor.png` match), every other character that isn't
   an ASCII letter `A`–`Z`, `a`–`z` or a space is dropped (`Jace, the
   Mind Sculptor` → `Jace the Mind Sculptor`, `Lim-Dûl's Vault` →
   `LimDuls Vault`, `Æther Vial` → `AEther Vial`, `Borrowing 100,000
   Arrows` → `Borrowing Arrows`), runs of spaces become one, the ends are
   trimmed, and case is ignored.

Art named before accents were folded, with them dropped instead
(`Norrbrke.png` for "Norrbärke"), still matches its card, beside any
new `Norrbarke-2.png`; nothing is renamed. New files get the folded name.

So `Niv-Mizzet, Parun.png` and `nivmizzet_parun.png` are Niv-Mizzet's art,
but `niv_mizzet_parun.png` is not (`niv mizzet parun` ≠ `nivmizzet
parun`). A card's name is keyed the same way (a version suffix on a name
is ignored). Renaming a card matches it again at once. The code is
`card::art_match`; `card::art_versions` builds on it.

- **The art shown** (the preview, exports, version 1 of the print) is
  the card's `art` if it has one, else its lowest-numbered version. An
  `art` that names a file matching the card is one of its versions; one
  that names another file (an older set's `card art/angel.png` on "Serra
  Angel") still works, and then the card's versions are the files beside
  that one with the same key, as before name matching.
- **The art printed** is `printed_art`'s versions, in order, else the art
  shown. Numbers with no file are skipped (and linted).
- **Two files for one number** (`serra_angel.png` and `Serra Angel.jpg`,
  or `x.png` and `x-1.png`): the first by path is used, and the card gets
  a warning.

The card tab's sidebar shows every version ("Art versions"), the one
shown highlighted. A click shows that version: it sets `art`, or, for
the version the card shows by name anyway, removes the `art` line. Each
tile's **print** box adds the version to `printed_art` or takes it out
(the line is left out when only the version shown is printed; the last
printed version can't be unticked). Both change only that line.
"+ Add version" copies the art shown to the next free number and shows
it; generated art goes there too (`docs/art.md`).

New files are named so they match the card, with an ASCII `-` and the
number (`numbered_path`, `version_base`):

- after the card's lowest-numbered matching file: `serra_angel.png` →
  `serra_angel-5.png`, `Serra Angel – 2.png` → `Serra Angel-5.png`;
- if its `art` names a non-matching file in `card art/`, after that file, so
  the new version shows beside it;
- with no art yet, after the card's file-name slug if that matches its
  name (`shivan_dragon-2.png`), else after its name with only ASCII
  letters and spaces (`NivMizzet Parun-2.png`). The first image of a
  card with no art at all is version 1, without a suffix.

The same name matching, behind a part keyword, gives a card its own
template parts: `template/cards/landsymbol-Island.png`,
`template/cards/frame_Serra Angel-2.png` ([templates.md,
"Per-card overrides"](templates.md#per-card-overrides)).

#### Deleting a version

A version is deleted from the file tree (right-click ▸ Move to Archive,
or the row's 🗑 on hover) or from the sidebar (a tile's × on hover, or
Move to Archive… in its right-click menu, then "Delete v3? Move to
Archive"). The file goes to the set's archive
(`<set>/.mtg/archive/`, Set ▸ Archive…; [development.md](development.md#the-archive)),
never for good, and every card that used it is fixed (`card::deleted`),
changing only these lines:

- **`art`** naming the deleted file: the card shows the next version up,
  else the nearest one down (deleting v4 of 1–4 shows v3). The line goes
  when that version is the one shown by name anyway, or when no version
  is left: the card falls back to name matching, so deleting its last
  image leaves the placeholder and the `no-art` lint.
- **`printed_art`** loses the deleted number (`[2, 4]` → `[2]`); the
  line goes when it empties. Other versions keep their numbers: nothing
  is renumbered, so a gap (v1, v2, v4) stays.
- **`[parts]`**, deleting a part override: the same rule as `art` for
  that part; the entry goes when the lowest version is left, and the
  table when it empties.

If another file has the deleted one's number (two files for one
version), the version isn't gone: `art` moves to that file and
`printed_art` stays. The deletion and the card changes are one commit in
the set's history ("Archive card art/lightning_bolt-4.png, update
card/lightning_bolt.toml"). The archive entry records the card changes,
so Restore in the Archive tab puts the image back (as the next free
number if a new version took its name meanwhile) and puts the `art`,
`printed_art` or `[parts]` lines back where they still apply. Deleting a
card file also goes to the archive and takes it out of the print runs
and booster files;
restoring it puts both back. Renaming an art file from the tree keeps its
extension and points cards whose `art` named it at the new name.

Lints (`card::lint::art`): a card with no matching image (`no-art`), an
`art` file that is gone (`art-missing`), two files for one version
(`art-duplicate-version`), `printed_art` numbers with no file
(`printed-art-unknown`), an image whose extension isn't its format
(`art-extension-mismatch`, with a fix that renames it), two cards whose names have the same key
(`art-key-shared`, in the set overview), and images in `card art/` that match
no card (`art-unmatched`, info, in the set overview).

### Flags

A card flagged for review has a top-level `flag = true`. Card ▸ Flag for
Review… (`⌘⇧L`, the card sidebar, the file tree's menu, Issues, a
selection in Cards) asks for an optional note: it sets the flag and
writes the note as the first comment of the card's
[review thread](#review-threads), by whoever is signed in, as any comment.
On a card already flagged it opens the Review view with the cursor in the
reply box instead: adding to what to look at is replying. Clear Flag
removes the flag. Both change only the `flag` line (added after the
card's other top-level fields), so comments and formatting stay. The
agent sets and clears flags with `set_fields`: `{"flag": "note"}` sets
`flag = true` and posts the note as the agent's comment (name "Agent", no
login), `{"flag": true}` flags without one and `{"flag": ""}` clears it.
Flagged cards show a flag in the file tree (its tooltip the thread's
latest comment), on their tab, in the set overview's grid and at the top
of the card sidebar with the thread's latest comments; the card filter's
Flagged (Filters ▸ Review) and `flag:` in the search box show only them,
`flag:` words matching the thread's comments
([features.md](features.md#flags-for-review)). In code: `card::flags`
(`set`, `clear`, `toggle` on a file; `set_text`, `clear_text` on its
text).

#### Flag notes from older versions

Versions before review threads kept the note in the field
(`flag = "Too strong at 3 mana?"`), and older versions still write it so.
When a set opens in this version, and when a sync brings in a card file
with such a note, the app moves the note into the card's thread and sets
`flag = true`, all of the set's notes in one history commit, "Move flag
notes into review threads":

- The comment's author and time are those of the commit that put the note
  in the card file (the history's `git log -S` on the file): a GitHub
  no-reply email (`42+anna@users.noreply.github.com`) gives the login,
  else the commit's name. When no commit has the note (not committed yet),
  or its commit carries the app's own name (a set's private history), the
  author is "flag note" (no login), at the commit's time or else the card
  file's modification time.
- The comment's file is `reviews/<card id>/<stamp>-flag-<hash>.md`, the
  hash eight hex digits of the card id and the note. Two people's apps
  moving the same note at once (each when it opens or syncs the set)
  write the same file with the same text, from the same shared history, so
  the sync merges the two migrations without a conflict; a thread that
  already has the note's file doesn't get another, and a set without
  notes is left as it is.
- A `flag = ""` becomes `flag = true` with no comment.

In code: `card::flag_notes` (`migrate`, `move_note` for the agent's).

### Review threads

A flagged card can have a conversation: its **review thread**, shown on
the card tab's Review view ([features.md](features.md#flags-for-review)).
Each comment is a file of its own, so two people commenting at once never
change the same file and a sync merges them by itself
([github.md](github.md#review-comments)):

```text
reviews/<card id>/<UTC date>-<UTC time>-<login>.md
reviews/serra_angel/20261206-154300-fredrik.md
reviews/serra_angel/20261130-091500-flag-1a2b3c4d.md   (a moved flag note)
```

```text
+++
login = "fredrik"
name = "Fredrik"
time = "2026-12-06T15:43:00Z"
+++
Too strong at 3 mana? Maybe {3}{W}{W}.
```

- The front matter (TOML between `+++` lines): `login`, the GitHub
  account that wrote it (left out when no account was signed in); `name`,
  its display name (or git's `user.name`); `time`, in UTC; and
  `resolves = true` or `reopens = true` on the comment Resolve and Reopen
  leave ("@fredrik resolved"). Then the text, which may run over several
  lines and use mana symbols. A file without front matter is all text.
- Shown oldest first, by `time` and then by file name; one person's two
  comments in the same second are `…-fredrik.md` and `…-fredrik-2.md`.
- The folder is the card's id (as print runs name cards: the file name
  without `.toml`, or its path in `card/` when two files share that name;
  [Subfolders](#subfolders)), found by the id, else the path in `card/`,
  else the file name. Renaming or moving a card (the file tree, the
  agent's `rename_card`) moves its thread folder with it, and undoing
  the rename moves it back. Archiving a card takes its comments into the
  same archive entry, and restoring it brings them back.
- **The flag is the thread's state.** A card with `flag` is open for
  review; a card with comments and no `flag` is resolved. What to look at
  is the first comment, an ordinary one (flagging with a note writes it).
  Writing a comment on a card that isn't flagged flags it
  (`flag = true`); Resolve clears the flag and leaves "@fredrik resolved",
  Reopen sets `flag = true` and leaves "@fredrik reopened"; every comment
  stays.
- A constructed deck has the same, in its format's folder
  ([deck-format.md](deck-format.md#flag-and-review-thread)).
- In code: `card::reviews` (the format, `thread_of`, `index`, `write`,
  `follow_ids`, `files`, `latest`). Archiving a whole folder of cards
  leaves their threads.

### Unknown fields

Fields the app doesn't know (a `watermark`, a misspelled `rules_txt`) are
kept (a card imported from Magic Set Editor keeps MSE's own fields in an
`[mse]` table, for export: [mse.md](mse.md#whats-kept)): the TOML view
edits the file's text as it is, and when the agent rewrites a card it
writes them back after the known fields. A rewrite by
the agent does drop comments and reformats the file; edits in the TOML
view never do.

Since the app ignores them, each gets an `unknown-field` warning
([set-format.md](set-format.md#lints)): at the top level, in a
`[[faces]]` table and in a `[lang.sv]` table (the card's or a face's).
When a field it knows is close (any case, `_` and `-` ignored, a letter
or two off on longer names, or two letters swapped), it says which —
"Unknown field `rules_txt`. Did you mean `rules_text`?" — and its fix
renames the key, keeping its value, comments and place in the file (Fix
all does them without the agent). When that field is there already
there is no fix: merge the two by hand. A card's own field in a
`[[faces]]` table (`lore`, `flag`) says to move it to the top level.
The fields it knows are `Card`'s, `Face`'s and `Translation`'s, as they
are written (`card::fields::known`). Only card files are checked:
keyword, art style, print run and booster files keep unknown fields
without a warning.

### Your own fields

Fields you keep for yourself are never flagged, and the app keeps them
as any unknown field: `notes` (a note or a `[notes]` table), anything
starting with `x_` or `x-` (`x_designer = "Fredrik"`) and `[mse]`, what
Magic Set Editor's import keeps. They work in `[[faces]]` and
`[lang.sv]` tables too. Examples:
[writing-toml.md](writing-toml.md#your-own-fields).

### Value types

Each field takes one kind of TOML value, text in quotes for most. P/T,
`loyalty`, `defense`, `galder` and `collector_number` take a number too, `lore`
and `archetype` one text instead of a list, `art_prompt` a list of text
instead of one ([Art prompts](#art-prompts)), and `printed_art` one number.
Anything else is an error saying which field, what it found and what it
wants, at the value's line ([Invalid files](#invalid-files)):
"line 2: `mana_cost` should be text in quotes, like "{2}{W}", found the
number 3". Examples: [writing-toml.md](writing-toml.md#value-types). In
code: `card::fields` (`kind`, `clarify`).

### Invalid files

A card whose TOML doesn't parse still opens. The TOML view shows the error
in its toolbar and the status bar, the tab title turns red, and the preview
keeps showing the last version that parsed. The text is still saved, so
the file on disk always matches the editor.
