# Set goals, archetypes and lints

What a set aims for and how it's checked: goals in `goals.toml`,
printed lines and collector numbers, draft archetypes in `set.toml`, the
Agent Instructions in `notes.md`, and the lints every card is checked with. The set folder and card fields are
in [card-format.md](card-format.md).

## Goals

A set says what it aims for in `goals.toml`, a file of its own in the
set's folder beside `set.toml`: goals for its size, rarities, colors,
mana curve and card types. The set page compares the cards with them
(actual vs goal, the color × rarity skeleton); its Edit Goals button
(and Set ▸ Edit Goals) opens `goals.toml`, whose Preview is the goal
settings, where you base the goals on another set ("Goals based on")
and edit each one; the agent sees the biggest gaps in its prompt.
Everything here is optional; unknown fields are kept.

```toml
preset = "zendikar"       # goals based on: fills in every goal not given; left out: "default"
# size = 60               # cards when done, basic lands left out; left out:
#                         # the base set's own size (Zendikar's 229)
creature_share = 0.6      # creatures among commons, 0 to 1

[rarities]                # counts; any left out come from the base set
mythic = 3

[colors]                  # counts: w u b r g (or white, blue, …),
w = 10                    # multicolor, colorless, land
multicolor = 4

# color_share = { w = 18, u = 18, b = 18, r = 18, g = 18, multicolor = 6, colorless = 2, land = 2 }
#                         # relative weights (percentages), split over size

curve = [0, 6, 13, 11, 9, 7, 4, 1]   # nonland cards by mana value 0 … 7+

[types]                   # creature instant sorcery enchantment artifact
planeswalker = 0          # planeswalker land other

[common_curve]            # each color's commons by mana value 0, 1, … 6+
default = [0, 2, 5, 5, 4, 2, 1]   # a shape (relative weights)
r = [0, 3, 6, 4, 3, 1, 1]         # a color's own shape instead
```

- **New sets** get a `goals.toml` with `preset = "default"` and a comment
  saying what it is. A set **without one** has the default's goals; Edit
  Goals makes the file from the same template.
- **Older sets** kept the goals in `set.toml` as a `[targets]` table (the
  same keys, under `[targets]`, `[targets.rarities]` and so on). When the
  app opens such a set it moves the table into a new `goals.toml` (its
  keys, sub-tables and comments as they were) and takes it out of
  `set.toml`, the rest of that file as it was, as one history step ("Move
  the set's goals to goals.toml"). If there is a `goals.toml` already it
  wins, and `[targets]` is only taken out. Until a set is opened in the
  app (the CLI, a set from before shared on GitHub), `set.toml`'s
  `[targets]` still counts when there is no `goals.toml`
  (`card::goals`, `card::project::load_set`).
- The goals' Preview writes into `goals.toml` only the lines a change
  names, keeping the rest of the file, comments included
  (`card::targets_edit::apply_goals`). A `goals.toml` that doesn't parse
  leaves the set with the goals `set.toml` has (or the default's) until
  it does; its Preview says so.

`set.toml` keeps the set itself: its name, code, default art style
(`art_style`, [art-styles.md](art-styles.md#picking-a-style)) and draft
archetypes. Its tab's Preview edits all of these in place
([features.md](features.md#settoml)), keeping the file's comments and
any settings it doesn't show:

```toml
name = "Sample Set"
code = "SMP"

[[archetypes]]
pair = "WU"               # two color letters, any order
name = "Fliers"
description = "Evasive creatures and tempo tricks."
```

How the goals become counts (`card::targets::Targets::resolve`):

- **Goals based on** (the `preset` key, named so for compatibility):
  `preset` names one of the sets below by id, name or code
  (`"zendikar"`, `"Time Spiral"`, `"BLB"`); left out (or unknown), the
  default. Only the goals come from it: the set's own cards, name, code
  and frames are unaffected. The base set is always at its full size,
  never scaled: Zendikar is 229 cards (its 20 basics apart) and every
  goal is its real number (101 C / 60 U / 53 R / 15 M, 39 white, 20
  lands, its curve, types and each color's real common curve); the
  default is 261. Picking one in the goal settings' "Goals based on" dropdown
  writes `preset = "…"` and removes `size` (and every explicit goal). The
  dropdown reads "Goals based on: Zendikar (229 cards)", its items
  "Zendikar (ZEN, 2009) — 229 cards · goals only", and the size says
  "Zendikar · 229 cards, +20 basics".
- **A custom size** (`size`, or typing one from 1 to 1000 in the goal
  settings' size field) sets only the total card goal; the other goals
  stay the base set's, so the set page and the goal settings note where they no longer add up
  to it. Typing the base set's own size removes `size`. A `set.toml` from
  when sizes scaled the base set keeps loading: its `size` is now just the
  total.
- **Explicit goals override the base set**, one value at a time: with
  `rarities = { mythic = 3 }` the other three rarities stay the base set's.
  Overridden goals no longer have to add up to the size; the set page
  shows when they don't. The goal settings call such goals "Custom (based
  on …)".
- **The goal settings** (`goals.toml`'s Preview) write the same keys: a rarity, color or type into
  `rarities`, `colors` or `types` (`{ mythic = 3 }`), the curve as one
  `curve = [...]` list, creatures at common as `creature_share` (55% is
  `0.55`), a color's common curve as its own row in `common_curve`
  (`r = [0, 2, 5, 5, 4, 2, 1]`; an older `curve` table moves
  there first). Its ↺ takes that one key out again (the whole curve, or
  the color's row), and Reset All to Base writes `preset` and takes out
  `size` and every explicit goal.
- **Size**: `size`; without it, the sum of all four `rarities`, else the
  base set's own size (the default's 261 when none is named).
- **Rarities**: counts. Special cards count toward no goal.
- **Colors**: counts per group. A land is in the `land` group whatever
  its color; any other card goes by [its
  colors](card-format.md#a-cards-colors): one color, several
  (multicolor, hybrid too) or none (colorless). `color_share` gives
  weights instead, split over the size; `colors` still wins where both
  give a group. (Before presets, `colors` held weights; move such a table
  to `color_share`.)
- **Curve**: nonland cards by mana value 0 to 7+, counts; longer lists
  fold into 7+. Left out, the base set's own curve.
- **Types**: a card counts once for each main type on its front face's
  type line, before the dash (`card::stats::CardType::all_of`): creature,
  instant, sorcery, enchantment, artifact, planeswalker, land. An
  artifact creature is an artifact *and* a creature, an enchantment
  creature both, a Dryad Arbor (Land Creature) a land and a creature, a
  vehicle or an equipment an artifact; subtypes don't count. A card with
  none of them (a battle) is `other`. This is how real set breakdowns
  are usually given (Scryfall's `t:artifact` finds artifact creatures),
  and how the card filter's Type matches, so the Card types panel, the
  filter's count, the presets, the skeleton's type picker and the agent's
  goal summary all agree. The types therefore add up to more than the
  set, and the set page doesn't flag that. Colors are counted apart: a
  red artifact creature is red, an artifact and a creature.
- **Skeleton** (color × rarity): a rarity's count times the color's
  share of the color goals. With one card type picked on the set page,
  each cell's goal for that type is the type's goal (`types`) shared out
  over the cells by their skeleton goals, rounded so they add up to the
  type's goal (`card::type_skeleton`): lands only over the Land row,
  every other type only over the other rows, as a creature is never in
  the Land row. It's an estimate (the goals don't say how many red
  common creatures there should be), so it's only on the set page and in
  Fill skeleton gaps' prompt, not a goal of its own.
- **Common curve**: each mono color's commons (common count × color
  share) split by a shape: the color's own list, `default`, or the
  base set's real common curve for that color. The older form,
  `curve` as a table with `default = [...]`, is read as
  `common_curve`.
- **Creature share**: among commons only; left out, the base set's.
- **Basic lands** count toward no goal (the base sets leave them out too).

## Goals based on another set

The sets goals can be based on (the code calls them presets) are real
sets' numbers, counted from Scryfall by
`script/presets-from-scryfall.py` into `crates/card/presets/*.toml` (run
it again to refresh them; `cargo test` doesn't touch the network). It
takes each set's booster cards, one print per Oracle card (showcase
reprints count once), with basic lands counted apart. Time Spiral is its
301-card main set: the 121 "timeshifted" reprints are a separate sheet
(Scryfall's TSB) and are left out. The default is written by hand: a
play-booster-era set of 261 with a small gold section.

The script also writes each set's cards beside its numbers,
`crates/card/presets/<code>.cards.csv`: one row per card counted in
its size, with only numbers and no names. Each row has the rarity, color
group, the main types it counts as, mana value, the front face's mana
cost, and a creature's power and toughness (`*` for anything but a plain
number). A split, adventure or modal double-faced card's other faces
follow its row as face rows, `+` in the rarity column, each with its own
color group, types, mana value, cost and power and toughness (a
transform or flip card's back, which isn't cast, has none). The card's
own row is unchanged, so a file without face rows still reads, every
card as its front. With a type picked and Costs on Each face, the
overviews judge and count the goal's faces of that type as they do yours
(one face must pass type, color and mana value); with Card's mana cost
only, each card once by its own row (its front's types, its colors a
split card's halves together, its mana value as the rules count it)
([features.md](features.md#creature-and-mana-cost-overviews-c-m)). The Creature and Mana cost overviews compare against these
([features.md](features.md#creature-and-mana-cost-overviews-c-m)),
filtered as the set's cards are: the colors by the mana cost's (a card
without one, as Ancestral Vision, by its color group), with
the filter's Including or Exactly mode, then M (two or more colors) and
C (no color, not a land) added in either mode, and by the filter's main
type (a card counts for each type it has; the Mana cost overview's type
summary takes the type's share of the cards shown with the type left
out, on each side). The
default has no cards of its own, so it compares with a **typical set**:
the seven real sets' cards together, each set weighted as one seventh, so
they add up to an average set of about 272 cards. Like any goal set, it
shows its real counts (here the seven sets' average), not counts scaled
to the goals' size.

A card with two or more colors is multicolor, hybrid included (Ravnica's
64 are 52 gold and 12 hybrid). Colorless means no color and not a land,
so Mirrodin's artifact creatures are colorless by color and both
artifacts and creatures by type (its 142 artifacts include them; the
types count once per type, so they add up to more than the size), and Rise of the Eldrazi's
colorless Eldrazi are among its 25. Level-up cards are plain creatures.
The sets' official sizes include their 20 basics: Mirrodin and Ravnica
306, Rise of the Eldrazi 248.

`preset =` takes a base set's id, name or set code in any case (`"mirrodin"`,
`"MRD"`, `"ravnica"`, `"Ravnica: City of Guilds"`, `"RAV"`,
`"rise-of-the-eldrazi"`, `"ROE"`, `"eldrazi"`).

| | Default | Invasion | Mirrodin | Ravnica | Time Spiral | Zendikar | Rise of the Eldrazi | Bloomburrow |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Year | — | 2000 | 2003 | 2005 | 2006 | 2009 | 2010 | 2024 |
| Cards (+ basics) | 261 | 330 (+20) | 286 (+20) | 286 (+20) | 281 (+20) | 229 (+20) | 228 (+20) | 261 (+20) |
| C / U / R / M | 101 / 80 / 60 / 20 | 110 / 110 / 110 / 0 | 110 / 88 / 88 / 0 | 110 / 88 / 88 / 0 | 121 / 80 / 80 / 0 | 101 / 60 / 53 / 15 | 100 / 60 / 53 / 15 | 81 / 100 / 60 / 20 |
| W / U / B / R / G | 44 each | 45 each | 28 each | 37 / 39 / 37 / 39 / 37 | 47 each | 39 / 39 / 39 / 38 / 39 | 40 each | 40 / 41 / 40 / 41 / 41 |
| Multicolor | 26 | 71 | 0 | 64 | 12 | 0 | 1 | 39 |
| Colorless (nonland) | 6 | 22 | 137 | 21 | 21 | 15 | 25 | 9 |
| Land (nonbasic) | 9 | 12 | 9 | 12 | 13 | 20 | 2 | 10 |
| Curve 0 / 1 / 2 / 3 / 4 / 5 / 6 / 7+ | 2 / 25 / 60 / 55 / 45 / 35 / 20 / 10 | 0 / 30 / 81 / 87 / 57 / 34 / 21 / 8 | 4 / 36 / 55 / 73 / 45 / 31 / 17 / 16 | 0 / 22 / 56 / 55 / 55 / 38 / 29 / 19 | 6 / 29 / 50 / 62 / 43 / 41 / 23 / 14 | 1 / 35 / 46 / 40 / 34 / 30 / 18 / 5 | 0 / 40 / 46 / 46 / 31 / 26 / 14 / 23 | 0 / 30 / 82 / 65 / 38 / 26 / 8 / 2 |
| Creature | 152 | 156 | 123 | 149 | 165 | 112 | 122 | 159 |
| Instant | 35 | 55 | 34 | 45 | 40 | 36 | 30 | 34 |
| Sorcery | 28 | 39 | 18 | 29 | 32 | 19 | 33 | 27 |
| Enchantment | 20 | 55 | 14 | 34 | 17 | 26 | 30 | 19 |
| Artifact (artifact creatures too) | 20 | 22 | 142 | 21 | 21 | 15 | 12 | 13 |
| Planeswalker | 3 | 0 | 0 | 0 | 0 | 3 | 2 | 1 |
| Land | 9 | 12 | 9 | 12 | 13 | 20 | 2 | 10 |
| Creatures at common | 60% | 51% (56/110) | 51% (56/110) | 55% (61/110) | 63% (76/121) | 54% (55/101) | 55% (55/100) | 60% (49/81) |

## Printed lines

`set.toml` can say what every card's collector line prints besides its
number and rarity (`docs/templates.md`, "Text styles"):

```toml
copyright = "™ & © 2026 Example Games"   # the legal line at the right; none if left out
language = "sv"                          # the set's language; its code after the set code (EN if left out)
```

`language` is also the language the cards are drawn and shown in: `sv`
draws them in Swedish, from their `[lang.sv]` tables and the dictionary,
and prints `SV` ([languages.md](languages.md)). `EN` or left out is
English.

Magic Set Editor's `copyright` comes in as `copyright` and goes back out
on export.

## Collector numbers

The app keeps every card's `collector_number` in order by itself; there is
no button to press. It renumbers the set when the cards change: a card
made (by hand, `⌘N`, the agent or a sync), duplicated, deleted, archived
or restored, or a field the order goes by edited (name, mana cost, type
line, `color`, layout, faces), and when a set opens with numbers out of
order, shared or missing. It waits until the set has been still for 1.5 s
(every edit, and every autosave while you type, starts the wait again),
while a tab still has edits to write, and while a card file doesn't parse.
Then it writes only the `collector_number` lines that differ (every other
line, comments included, stays), in the background, as one **Renumber
cards** commit in the history; open tabs follow without moving the caret
or taking focus. A card written while it worked keeps its edit and is
numbered by the next renumbering.
(`card::numbering`, `workspace/numbering.rs`.)

The order:

1. **Sections**: white, blue, black, red, green, multicolor,
   colorless (not artifacts), colorless artifacts, non-basic lands,
   basic lands.
   - A basic land (`Basic` and `Land` in the type line) is always last.
   - Otherwise an explicit `color` naming a frame decides (`gold` →
     multicolor, `artifact` → artifacts, `land` → lands, `colorless` →
     colorless), as it does for the frame.
   - Otherwise a land is a non-basic land, whatever its color; any other
     card goes by [its front's colors](card-format.md#a-cards-colors): one is that
     color's section, two or more multicolor, none colorless (or
     artifacts for an artifact). A hybrid symbol counts every color in it
     (`{G/W}` is multicolor, `{2/R}` red); Phyrexian `{W/P}` is white. A
     colored artifact goes with its color.
   - A split card's halves count together (Fire // Ice is multicolor);
     an adventure, transform, modal double-faced, flip or meld card goes
     by its front.
2. Within a section, by **name** (the front's, ignoring case, then
   exactly), then by **file name**, so two cards of the same name still
   get the same numbers everywhere.
3. Numbers run from `001` (four digits from 1,000 cards, and so on).
4. **Tokens** (`layout = "token"`, or `Token` in the type line) are
   numbered on their own, `T1`, `T2`, …, in the same order.
5. **One number per file**: a card's back face, its adventure, the other
   half of a split card and a melded card (a `[[faces]]` entry) share its
   number.

The numbers depend only on the cards, never on the order files are read
in or who renumbered, so collaborators sharing a set on GitHub get the
same numbers. If two people add cards at once and both renumber, the
merge takes yours for any `collector_number` you both changed differently
(nothing to resolve; [github.md](github.md#when-you-both-changed-the-same-thing))
and the merged set is renumbered after it.

Print runs and booster files name cards by file, so renumbering changes
nothing in them and makes no run or booster file out of date
([print-runs.md](print-runs.md#warnings)).

## Archetypes

Each `[[archetypes]]` entry is a two-color draft archetype. Cards say
which they are for with `archetype`:

```toml
name = "Skyward Lancer"
archetype = ["WU"]        # or archetype = "WU"
```

The set page's archetype panel shows, per pair:

- whether it has a **signpost uncommon**: an uncommon whose mana cost is
  exactly the pair's two colors;
- how many **commons** are tagged for it (`archetype` naming the pair, in
  any order).

## Custom card types

Each file in `card types/` describes a [custom card type](card-types.md#custom-card-types).

## Keywords

A set's own keywords are files, one per keyword in `keywords/`, with how
each is written, its reminder text (drawn on cards after the keyword) and
a note on how it works: [keywords.md](keywords.md). Sets from before kept
them in `set.toml` as `[[keywords]]` tables, which are still read and
move into files when the app opens the set
([keywords.md](keywords.md#older-sets-keywords-in-settoml)).

### Built-in keyword reminders

**Fix** adds parenthesized reminders to editable rules text, not just
the preview. It runs locally. For example, `Ward {2}` keeps its actual
cost; `When this creature enters, scry 2.` gets the reminder after the
period. Existing reminders stay put. A set's own keyword takes precedence.
If a cost, a list or another part is ambiguous, the lint offers no partial
edit to that face. Commands shows the AI fallback instead, dimmed when
AI is off. A card with `auto_reminder = false` opts out.

By default, check commons, skipping familiar evergreen abilities and
ordinary instructions like “Draw a card,” “Destroy target creature” or
“Transform this creature.”
To change that, add this optional table to `set.toml`:

```toml
[reminder_lints]
rarities = ["common", "uncommon"]
include = ["flying", "trample", "mill"]
exclude = ["cycling"]
```

Use English keyword names for both English and Swedish. `include` adds
to the defaults, `exclude` wins, and `"*"` matches everything. An empty
`rarities` list turns this check off. The offline catalog follows the
[Comprehensive Rules](https://magic.wizards.com/en/rules) (November 6,
2026, sections 701 and 702, plus Adventure). Its short explanations
aren't the full rules. Knowing a keyword doesn't mean every use is safe
to change automatically.

## Set symbol

The set symbol is part of the set's template,
`template/set-symbol/symbol.svg`, not a file in the set's folder
([templates.md](templates.md#set-symbol)). Sets from before had it there
with `symbol = "symbol.svg"` in `set.toml`; it moves into the template
(and the line out of `set.toml`) when the app opens the set, in one
history commit. `symbol = "…"` naming a file in a subfolder is still read
as an override. `symbol_size = 85` sets the size in percent (50–115,
default 100). `symbol_offset = [-2, 1]` moves the symbol two pixels left
and one down on a regular 744 px card. X ranges from −20 to 20 and Y
from −12 to 12, subject to the room on each layout. Smaller layouts
scale the offsets with their symbol box. [Set symbol overview](templates.md#set-symbol)
removes the design, size and position overrides on a full reset. Read-only Magic sets store
display preferences in `.mtg/set-symbol-display.toml`, not in `set.toml`.

## Agent Instructions

Agent Instructions are standing instructions sent with every AI request
for this set: the decisions that hold for the whole set, such as
"Flavor text stays under 15 words" or "Red creatures are Dwarves or
Humans, never Goblins". They are kept in `notes.md` in the set's
folder, beside `set.toml` (the name is older than the feature's; sets
that have the file read the same). It is plain Markdown; a new file
starts with an `# Agent Instructions` heading and a line saying what it
is, the app adds list items, and leaves the rest as you wrote it (an
older file's `# Set notes` heading too):

```markdown
# Agent Instructions

Standing instructions for the AI agent, sent with every AI request for this set. Edit them freely.

- No flavor text on commons.
- Red creatures in this set are Dwarves or Humans, never Goblins.
- Keep flavor text short: 12 words at most.
```

Every agent request carries the file in full near the top (8,000
characters at most), and the agent follows it. It adds lines only as a
change you see and can undo: when you state a decision for the whole
set, when you click **✎ Save this chat's decisions as Agent
Instructions** in a chat, or when you accept an instruction the panel
suggests after you changed the agent's text the same way three times
(shortened, lengthened, emptied or undone;
[agent.md](agent.md#agent-instructions)); **Open notes.md** there opens
the file. Edit it as any file (it opens as Markdown, with History); it is in the set's
history and shared on GitHub with the set. Use a lore page marked
`Agent: always` for the world's rules (names, wording in the set's
language, [lore.md](lore.md#the-agent-and-lore)) and Agent Instructions
for decisions about the cards.

## Lints

`card::lint` checks each card against modern Oracle templating and the
card format; a set's own rules, in `checks.toml`, run as lints beside
these ([checks.md](checks.md)). Every lint has an id, a severity (error, warn, info), a
message and, where the fix is clear, a fix that changes only the fields it
names (`card::lint::apply_fix`, which keeps every other line of the file,
comments included). The card tab shows a card's lints with their fixes;
Cards badges cards that have any and Issues lists them by kind; the agent sees the open card's.
The art lints read the disk (`card::lint::art`); the last two compare
cards with each other, so only Issues shows them. Lints are worked
out again on every change (a card tab as you type, Issues for each
file the watcher reports, its set-wide ones with them); both say when
they last ran, and that they are out of date while a card's TOML doesn't
parse, keeping the last good text's lints until it does
(`crate::lint_freshness`).

A card's translations (`[lang.sv]`, `[faces.lang.sv]`) are linted too,
in every language the card has ([languages.md](languages.md#lints-and-translations)):
the lints marked "any language" below also run on each translation's own
text, their messages starting with the language ("Swedish: …"), and an
English fix changes the translation the same way where the dictionary
can, in the same click (Issues' "Fix all" too). What it can't change
stays a lint on the translation without a fix, to update by hand.

| Id | Severity | What | Fix |
| --- | --- | --- | --- |
| `unknown-field` | warn | A key the app doesn't know, at the top level, in a `[[faces]]` table or in a `[lang.sv]` table (`card::lint::unknown_field`); never `notes`, `x_…`/`x-…` or `[mse]` ([card-format.md](card-format.md#your-own-fields)). Says the known key it is likely a typo of ("Did you mean `rules_text`?"), or that a card's field in a face belongs at the top level | Renames the key, keeping its value and formatting, when a known key is close and not there already |
| `mana-cost-syntax` | error | Text outside braces, unknown symbols, `{T}` in a cost | `2WW` → `{2}{W}{W}` |
| `rules-symbol` | warn | An unknown `{…}` symbol in rules text; any language | — |
| `type-line-hyphen` | warn | `Creature - Angel`; any language | em dash |
| `type-line-dash` | error | `Creature Angel`: no em dash before subtypes; any language | adds it |
| `pt-non-creature` | error | Power/toughness on a non-creature (Vehicles are fine) | removes them |
| `pt-missing` | error | A creature without power or toughness | — |
| `counter-missing` | error | A custom card type without its required starting counter | — |
| `counter-invalid` | error | Counter is not a whole number at or above the configured minimum | — |
| `counter-wrong-type` | warn | Counter field on a face that does not use it | — |
| `counter-ambiguous` | error | Multiple custom types or both a current and a legacy counter field on a face | — |
| `loyalty-missing` | error | A planeswalker without loyalty | — |
| `loyalty-non-planeswalker` | warn | Loyalty on anything else | removes it |
| `self-name` | warn (info on instants/sorceries) | The card's name where modern text says "this creature", "this artifact", "this spell"; legendary cards keep their (short) name; any language | replaces it |
| `cardname` | error | `CARDNAME` or `~`; any language | "this …", or a legendary card's short name |
| `etb-wording` | warn | "enters the battlefield" | "enters" |
| `loyalty-hyphen` | warn | `-2:` with a hyphen; any language | `−2:` |
| `rules-hyphen` | warn | ` - ` where an em dash goes (`Landfall — …`); any language | em dash |
| `keywords-one-line` | info | Evergreen keywords on separate lines (`Flying` / `Vigilance`); any language | `Flying, vigilance` |
| `keyword-order` | info | Keywords out of Oracle order (flying, menace, first strike, double strike, deathtouch, vigilance, lifelink, reach, trample, haste, hexproof, indestructible); any language | reorders |
| `reminder-text` | info | Missing keyword reminders (English and Swedish; [set preferences](#built-in-keyword-reminders)) | Add known reminders with the card's own costs and numbers |
| `type-reminder` | warn | A Saga, a Class or a set-defined card type (a Rune, [card-types.md](card-types.md)) whose rules text has no reminder text in parentheses: the app draws reminders only for the set's keywords, so these cards carry their own (`card::lint::type_reminder`); not with `auto_reminder = false`; any language | A Saga's lore counter reminder (up to its last chapter) or a Class's level reminder, put first; none for a set card type |
| `ability-word` | info | A line starting with an ability word without italics (`Landfall — …`); any language | `<i>Landfall</i> — …` ([card-format.md](card-format.md#italics)) |
| `keyword-parameters` | warn | A set keyword written without the parameters its `pattern` wants (`Pack` for `Pack {N}`, `Stonecast.` for the action `Stonecast {N}.`), or with some when it has none ([keywords.md](keywords.md)) | — |
| `empty-rules` | warn | No rules text on an instant, sorcery, enchantment, non-creature artifact, planeswalker, battle or non-basic land | — |
| `missing-art-prompt` | warn | No `art_prompt` (and no `card_image`) | — |
| `art-prompt-language` | warn | An `art_prompt` that isn't in English, which the image model follows best (`card::lint::art_prompt`): of 8 or more words, outside quotes and the card's names, at least 2 and a tenth are Swedish, German, French or Spanish function words ("och", "und", "les", "con") or have letters English doesn't use (å, ß, ñ), and they outnumber English function words | — (the agent's Fix lints translates it) |
| `art-prompt-style` | warn | An `art_prompt` with style words (`card::lint::art_prompt_style::PHRASES`), outside quotes and the card's names: media and technique ("watercolor", "oil painting", "gouache", "sepia ink", "linocut", "3D render", "cel-shaded", "impasto", "illustration"), palette and lighting as a look ("palette", "muted tones", "warm light", "golden hour", "chiaroscuro", "moody", "cinematic", "bokeh"), texture, film and camera ("film grain", "35mm"), "style", "in the style of", "artstation" and artists (Rutkowski, Mucha, John Bauer, Frazetta, …). The look is the card's art style, which the app adds; content stays unflagged ("a red cloak", "moonlight on the water"; "moonlit palette" is flagged by "palette"; [art.md](art.md#content-not-style)) | — (the agent's Fix lints rewrites it to the content) |
| `no-art` | warn | No `art` and no image in `card art/` matching the card's name (`docs/card-format.md`, "Art versions") | — |
| `art-missing` | warn | `art` names a file that isn't there | — |
| `art-duplicate-version` | warn | Two images are the same version of the card's art (`bolt.png` and `Bolt-1.jpg`) | — |
| `printed-art-unknown` | warn | `printed_art` names a version with no image | — |
| `art-extension-mismatch` | warn | An image of the card's isn't in the format its extension says (a JPEG named `.png`); it still renders, read by its content | Rename it to the right extension, and the `art`/`card_image` line naming it |
| `art-key-shared` | warn | Two cards' names normalize to the same key, so they match the same images (Issues only) | — |
| `keyword-translation` | warn | In a set whose `language` isn't English: the English rules text uses a set keyword that the translation doesn't write as that keyword, so it gets no reminder text (`Stenkast 4.` for a keyword with no `[lang.sv]` name; [languages.md](languages.md#keywords)) | — |
| `outdated-term` | warn | An earlier dictionary word in a translated card or keyword ([terminology](languages.md#terminology-in-issues)) | Replace the exact word at its source when confirmed by the English |
| `translation-term` | info | A term in the original without its expected translation ([terminology](languages.md#terminology-in-issues)) | — |
| `translation-missing` | info | In a set whose `language` isn't English: a card (or face) with English text in a field and no translation of it in `[lang.sv]`; the type line only when the dictionary leaves a word untranslated, the rules text not when it is only keywords it translates ([languages.md](languages.md#what-stays-english)) | — |
| `art-unmatched` | info | An image in `card art/` that matches no card and no card's `art` names (Issues only) | — |
