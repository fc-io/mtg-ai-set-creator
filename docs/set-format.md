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
