# Set targets and archetypes

`set.toml` can say what the set aims for. The set overview compares the
cards with it (target vs actual, the colour × rarity skeleton, the
archetype panel) and the agent sees the biggest gaps in its prompt.
Everything here is optional; unknown fields are kept.

```toml
name = "Sample Set"
code = "SMP"

[targets]
size = 60                 # cards when done; left out, the current count
creature_share = 0.6      # creatures among commons, 0 to 1

[targets.rarities]        # left out: 101 / 80 / 60 / 20 scaled to size
common = 23
uncommon = 18
rare = 14
mythic = 5

[targets.colors]          # relative weights, scaled to size
white = 17                # left out: mono colours 17, multicolor 10,
blue = 17                 # colorless 5
black = 17
red = 17
green = 17
multicolor = 10
colorless = 5

[targets.curve]           # each colour's commons by mana value 0, 1, … 6+
default = [0, 2, 5, 5, 4, 2, 1]   # relative weights (the default)
red = [0, 3, 6, 4, 3, 1, 1]       # a colour's own curve instead

[[archetypes]]
pair = "WU"               # two colour letters, any order
name = "Fliers"
description = "Evasive creatures and tempo tricks."
```

How the targets become counts (`card::targets::Targets::resolve`):

- **Size**: `size`; without it, the sum of `rarities`, or the set's
  current card count.
- **Rarities**: given counts, or the play-booster split
  101 C / 80 U / 60 R / 20 M scaled to the size. Special cards count
  toward no target.
- **Colours**: the weights scaled to the size. A card's colour group is
  its mana cost's: one colour, several (multicolor) or none (colorless,
  which takes in artifacts and lands).
- **Skeleton** (colour × rarity): a rarity's count times the colour's
  share.
- **Curve**: each mono colour's commons (common count × colour share)
  split by the weights. Lists longer than seven fold into 6+.
- **Creature share**: among commons only.

Rounding keeps parts adding up to the whole (largest remainders first).

## Archetypes

Each `[[archetypes]]` entry is a two-colour draft archetype. Cards say
which they are for with `archetype`:

```toml
name = "Skyward Lancer"
archetype = ["WU"]        # or archetype = "WU"
```

The overview's archetype panel shows, per pair:

- whether it has a **signpost uncommon**: an uncommon whose mana cost is
  exactly the pair's two colours;
- how many **commons** are tagged for it (`archetype` naming the pair, in
  any order).

## Lints

`card::lint` checks each card against modern Oracle templating and the
card format. Every lint has an id, a severity (error, warn, info), a
message and, where the fix is clear, a fix that changes only the fields it
names (`card::lint::apply_fix`, which keeps every other line of the file,
comments included). The card tab shows a card's lints with their fixes;
the overview badges cards that have any; the agent sees the open card's.
The art lints read the disk (`card::lint::art`); the last two compare
cards with each other, so only the set overview shows them.

| Id | Severity | What | Fix |
| --- | --- | --- | --- |
| `mana-cost-syntax` | error | Text outside braces, unknown symbols, `{T}` in a cost | `2WW` → `{2}{W}{W}` |
| `rules-symbol` | warn | An unknown `{…}` symbol in rules text | — |
| `type-line-hyphen` | warn | `Creature - Angel` | em dash |
| `type-line-dash` | error | `Creature Angel`: no em dash before subtypes | adds it |
| `pt-non-creature` | error | Power/toughness on a non-creature (Vehicles are fine) | removes them |
| `pt-missing` | error | A creature without power or toughness | — |
| `loyalty-missing` | error | A planeswalker without loyalty | — |
| `loyalty-non-planeswalker` | warn | Loyalty on anything else | removes it |
| `self-name` | warn (info on instants/sorceries) | The card's name where modern text says "this creature", "this artifact", "this spell"; legendary cards keep their (short) name | replaces it |
| `cardname` | error | `CARDNAME` or `~` | "this …", or a legendary card's short name |
| `etb-wording` | warn | "enters the battlefield" | "enters" |
| `loyalty-hyphen` | warn | `-2:` with a hyphen | `−2:` |
| `rules-hyphen` | warn | ` - ` where an em dash goes (`Landfall — …`) | em dash |
| `keywords-one-line` | info | Evergreen keywords on separate lines (`Flying` / `Vigilance`) | `Flying, vigilance` |
| `keyword-order` | info | Keywords out of Oracle order (flying, menace, first strike, double strike, deathtouch, vigilance, lifelink, reach, trample, haste, hexproof, indestructible) | reorders |
| `reminder-text` | info | A non-evergreen keyword (prowess, scry, kicker, …) at common without reminder text | — |
| `empty-rules` | warn | No rules text on an instant, sorcery, enchantment, non-creature artifact, planeswalker, battle or non-basic land | — |
| `missing-art-prompt` | warn | No `art_prompt` (and no `card_image`) | — |
| `no-art` | warn | No `art` and no image in `art/` matching the card's name (`docs/card-format.md`, "Art versions") | — |
| `art-missing` | warn | `art` names a file that isn't there | — |
| `art-duplicate-version` | warn | Two images are the same version of the card's art (`bolt.png` and `Bolt-1.jpg`) | — |
| `printed-art-unknown` | warn | `printed_art` names a version with no image | — |
| `art-key-shared` | warn | Two cards' names normalise to the same key, so they match the same images (set overview only) | — |
| `art-unmatched` | info | An image in `art/` that matches no card and no card's `art` names (set overview only) | — |
