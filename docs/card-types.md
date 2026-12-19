# Card types

Every kind of card the built-in template draws, each with a minimal card
file and the card it renders. The examples render as shown: each image is
the file above it drawn by `card-render`
([cli.md](cli.md#card-render)), with art from the sample set. Every field
is in [card-format.md](card-format.md); the layout files behind each kind
are in [templates.md](templates.md#layouts).

| Type | `layout =` | Example | |
| --- | --- | --- | --- |
| Normal (creatures, spells, lands, artifacts) | `normal` or left out | Serra Angel | [Normal](#normal) |
| Planeswalker | left out (type line) | Jace, the Mind Sculptor | [Planeswalker](#planeswalker) |
| Rune (custom) | left out (type line) | Ember Seal | [Rune](#rune) |
| Token | `token` or left out (type line) | Soldier | [Token](#token) |
| Saga | `saga` or left out (type line) | History of Benalia | [Saga](#saga) |
| Class | `class` or left out (type line) | Druid Class | [Class](#class) |
| Leveler (level up) | `leveler` or left out (rules text) | Student of Warfare | [Leveler](#leveler) |
| Adventure | `adventure` | Bonecrusher Giant // Stomp | [Adventure](#adventure) |
| Transform (double-faced) | `transform` | Delver of Secrets // Insectile Aberration | [Transform](#transform) |
| Modal double-faced (MDFC) | `modal_dfc` | Valakut Awakening // Valakut Stoneforge | [Modal double-faced](#modal-double-faced) |
| Battle | `battle` or left out (type line) | Invasion of Tarkir // Defiant Thundermaw | [Battle](#battle) |
| Split | `split` | Fire // Ice | [Split](#split) |
| Aftermath | `aftermath` | Destined // Lead | [Aftermath](#aftermath) |
| Fuse | `fuse` | Turn // Burn | [Fuse](#fuse) |
| Flip | `flip` | Bushi Tenderfoot // Kenzo the Hardhearted | [Flip](#flip) |
| Meld | `meld` | Gisela + Bruna → Brisela | [Meld](#meld) |

**Faces.** A card with more than one face keeps its first face (the
front, the left or top half, the creature of an adventure) in the
top-level fields and each other face in a `[[faces]]` table at the end of
the file, with its own `name`, `mana_cost`, `type_line`, `rules_text`,
`power`/`toughness` and so on. Rarity, border and collector number are
shared ([card-format.md](card-format.md#layouts-and-faces)).

**Art.** Art matches by name: `card art/delver_of_secrets.jpg` is the
front, `card art/insectile_aberration.jpg` the back. Double-faced, split
and meld cards want art for each face; adventure, flip, class, saga and
token cards have one art, the card's.

## Normal

A single-faced card in the modern (M15) frame: creatures, instants,
sorceries, enchantments, artifacts and lands. Example: Serra Angel.

```toml
name = "Serra Angel"
mana_cost = "{3}{W}{W}"
type_line = "Creature — Angel"
rarity = "uncommon"
rules_text = "Flying\nVigilance"
flavor_text = "Born with wings of light and a sword of faith, this angel embodies the virtues of the Serra."
power = "4"
toughness = "4"
```

![Serra Angel](screenshots/card-types/normal.jpg)

The frame follows the mana cost and type line by itself; `color`,
`border` and `frame_effect` override it
([card-format.md](card-format.md#a-card),
[templates.md](templates.md#colours-lands-and-artifacts)):

- **Legendary**: a crown over the title bar (`Legendary Creature — …`).
- **Gold and hybrid**: two colours give gold with both pinlines
  (Niv-Mizzet, Parun); hybrid symbols only (`{R/G}`) a hybrid frame
  split between the colours. `color = "blue, red"` picks one by hand.
- **Artifact and colourless**: a colourless artifact gets the artifact
  frame (Sol Ring).
- **Lands**: the land frame, tinted by the mana it makes (Sunpetal Grove,
  green and white). Basic lands (`Basic Land — Island`) get the big mana
  symbol in the text box.
- **Devoid**: a rules line starting with Devoid, or a colourless card
  with a cost, shows the art through the frame (Kozilek's Return).
- **Snow**: a `Snow` type gets the frosted frame (Blizzard Brawl).
- **Nyx**: an enchantment creature or artifact gets the starry frame
  (Eidolon of Countless Battles).
- **Border**: `border = "white"`, `"silver"` or `"borderless"` (the art
  runs to the frame's sides).

![Frame variants: gold legendary, hybrid, artifact, land, basic land, devoid, snow and nyx](screenshots/card-types/frames.jpg)

## Planeswalker

A planeswalker with loyalty abilities, in the planeswalker frame. No
`layout`: `Planeswalker` in the type line picks the frame. Example: Jace,
the Mind Sculptor.

```toml
name = "Jace, the Mind Sculptor"
mana_cost = "{2}{U}{U}"
type_line = "Legendary Planeswalker — Jace"
rarity = "mythic"
rules_text = """
+2: Look at the top card of target player's library. You may put that card on the bottom of that player's library.
0: Draw three cards, then put two cards from your hand on top of your library in any order.
−1: Return target creature to its owner's hand.
−12: Exile all cards from target player's library, then that player shuffles their hand into their library."""
loyalty = "3"
```

![Jace, the Mind Sculptor](screenshots/card-types/planeswalker.jpg)

- `loyalty`: the starting loyalty, in the shield at the bottom right.
- **Short or tall frame.** As printed, a planeswalker with three
  abilities or fewer gets the shorter frame, its type line where a
  regular card's is and 72 px more art. It is used when the text fits
  there at 24 px or larger, in every language the card has; four
  abilities, or more text, get the tall frame above. Nothing to set on
  the card; a set's template can change the rule
  ([templates.md](templates.md#short-and-tall-planeswalker-frames)).

![Tezzeret the Seeker, three abilities in the short frame](screenshots/card-types/planeswalker-short.jpg)
- Each line starting with a cost (`+2:`, `0:`, `−1:`, `-X:`) is an
  ability with a loyalty badge; a plain `-` works as a minus sign. Lines
  without a cost are static abilities.

## Custom card types

Choose **Set ▸ New Card Type…**. The app creates and opens
`card types/fortress.toml` in the set. Edit the example or keep it and
try this card in `card/gate.toml`:

```toml
name = "North Gate"
mana_cost = "{2}{W}"
type_line = "Fortress"
durability = 5
rules_text = "When this fortress enters, create a 1/1 white Soldier creature token."
```

The number in the bottom-right shield is the starting durability. Change
`display` to `"plate"` in the type file to draw it on a plate instead.
You don't need to edit any cards or restart the app. Each set has its own
definitions and shares them with the set, just like [keywords](keywords.md).

Here is the [bundled Rune definition](../crates/card/src/rune.toml).
To change Runes just in your set, copy it to `card types/rune.toml`:

```toml
name = "Rune"
layout = "normal"
shared = true
attackable = true
defender = "opponent_of_attacker"
rules = "A Rune enters with the indicated number of Galder counters. Both players may use it on the same terms, regardless of who controls it. Either player may attack it; the other may block. The individual card specifies how Galder counters are removed. A Rune with no Galder counters is put into its owner's graveyard."

[counter]
name = "Galder"
field = "galder"
legacy_field = "strength"
display = "shield"
position = "bottom_right"
minimum = 1

[lang.sv]
name = "Runa"
counter = "Galder"
```

- **Name:** one word, case-insensitive. Use it before the dash on the
  English type line. A subtype with the same name does not count. Use
  only one custom type per face. The name, not the filename, identifies
  the type. Duplicate definitions and invalid files are reported.
- **Layout:** `normal` (default) or `planeswalker`. Set this in the type file
  for the whole type, or put `layout = "planeswalker"` in a single card's
  TOML to use that frame on just that card. It doesn't change the card's
  type or how players use its counters. See the [Rune example](#rune).
- **Shared use:** `shared = true` means both players may use the permanent
  on the same terms, regardless of who controls it.
- **Combat:** for an attackable type choose `controller` (its controller
  defends) or `opponent_of_attacker` (either player can attack; the other
  defends). Otherwise omit both settings. The AI reads these settings
  and `rules`. Players resolve them at the table. Include any reminder
  text you want printed in the card's `rules_text`.
- **Counter:** optional. Use a new lowercase field like `durability`, not
  `loyalty` or another existing card field. Set a whole number on each
  matching face, at least `minimum` (default 1). The display is `shield`
  (default) or `plate`, both at `bottom_right`. Removing or renaming a
  definition does not rewrite existing cards. An optional `legacy_field`
  accepts an older field name without converting files. Use one key only.
- **Language:** `[lang.sv]` supplies the Swedish type name and counter
  label. Use the same language codes as [card translations](languages.md).
  A type line translated on the card itself takes precedence.

You can also ask the agent to edit a definition that already exists in
your set. For example, “Remove `legacy_field` from `@card types/rune.toml`
and keep `field = "galder"`.” The change list shows the field being
removed. If a Rune still relies on `strength`, update that card first.
The bundled definition and other sets are unaffected. Use **Undo** to
restore the previous file.

The **Type** filter lists a custom type once a card in the set uses it
on either face. Choose **All custom types** to see them together. An
unused definition or a subtype such as `Enchantment — Rune` doesn't count.

The editor checks the counter, offers a suggestion for it and includes
the definition in the AI context.
Cockatrice exports put the starting value in the text as well as on
the rendered card. Existing Runes work even without a type file.

## Rune

A custom permanent for two-player games. Put `Rune` before the dash on
the type line. An `Enchantment — Rune` is still an enchantment with the
Rune subtype and has no Galder counters.

```toml
name = "Ember Seal"
layout = "planeswalker"
mana_cost = "{R}"
type_line = "Rune"
galder = 3
rules_text = """
(Either player may use or attack this Rune. The other may block. At zero Galder counters, put it into its owner’s graveyard.)
−1: Whenever a source deals damage to this Rune, remove that many Galder counters from it. That source’s controller may exile the top card of their library and play it until the beginning of their next end step. If the source was a creature, this Rune deals 3 damage to it. Otherwise, that player loses 3 life."""
```

- **Frame.** The `−1:` prefix draws a badge over the left edge beside the
  damage trigger. With this little text the Rune gets the short
  planeswalker frame and more art ([Planeswalker](#planeswalker)). Here it means one counter per point of damage, not an
  activated loyalty ability. The bottom-right shield shows `galder = 3`.
- **Galder.** The shield shows how many Galder counters the Rune enters
  with. Both players can use it on the same terms. Each Rune says how its
  counters are removed; damage does **not** remove them by default.
  With none left, the Rune goes to its owner's graveyard.
- **Combat.** Either player can attack it, even its controller. The
  attacking player's opponent can block as usual. Damage effects that
  can hit any target can also hit a Rune.
- **This example only.** Each source that deals damage triggers the ability
  once. A 2/2 hitting this Rune removes two Galder counters, gives
  its controller one chance to exile a card and takes 3 damage back.
  A burn spell instead costs its controller 3 life. Declining to exile
  does not prevent the penalty. Normal costs and timing apply.

The editor draws the shield. Write the reminder and the individual
Rune's abilities in `rules_text`; players resolve them at the table.
Cockatrice exports include the starting Galder count in the card text.

## Token

A token: full art, the name in small caps on a full-width plate. Picked
by `Token` in the type line. Example: Soldier.

```toml
name = "Soldier"
type_line = "Token Creature — Soldier"
color = "white"
power = "1"
toughness = "1"
```

![Soldier token](screenshots/card-types/token.jpg)

- Tokens have no mana cost, so set `color` for the frame.
- With `rules_text`, the text sits centred on a see-through box over the
  art; without it, the type line moves to the bottom.

## Saga

Chapters down the left, the art on the right. Picked by the `Saga`
subtype. Example: History of Benalia.

```toml
name = "History of Benalia"
mana_cost = "{1}{W}{W}"
type_line = "Enchantment — Saga"
rarity = "mythic"
rules_text = """
(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)
I, II — Create a 2/2 white Knight creature token with vigilance.
III — Knights you control get +2/+1 until end of turn."""
```

![History of Benalia](screenshots/card-types/saga.jpg)

- The reminder text in parentheses comes first.
- Each chapter is a line starting with Roman numerals and an em dash:
  `I — …`, or `I, II — …` for chapters that share text. Each gets a
  hexagon badge.

## Class

Levels on the right, the art on the left. Picked by the `Class` subtype.
Example: Druid Class.

```toml
name = "Druid Class"
mana_cost = "{1}{G}"
type_line = "Enchantment — Class"
rarity = "uncommon"
rules_text = """
(Gain the next level as a sorcery to add its ability.)
<i>Landfall</i> — Whenever a land you control enters, you gain 1 life.
{2}{G}: Level 2
You may play an additional land on each of your turns.
{4}{G}: Level 3
When this Class becomes level 3, target land you control becomes a creature with haste and "This creature's power and toughness are each equal to the number of lands you control." It's still a land."""
```

![Druid Class](screenshots/card-types/class.jpg)

- The text before the first level line is level 1.
- Each `{cost}: Level N` line becomes a bar with the cost and `Level N`;
  the lines under it are that level's abilities.

## Leveler

Rise of the Eldrazi's level up cards: the text box in bands, one per
level, each with a level badge and its own P/T. Picked by rules text with
a `Level up` line followed by `LEVEL` lines, so text copied from Scryfall
works as it is. Example: Student of Warfare.

```toml
name = "Student of Warfare"
mana_cost = "{W}"
type_line = "Creature — Human Knight"
rarity = "rare"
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

![Student of Warfare](screenshots/card-types/leveler.jpg)

- `Level up {cost}`: the level up cost, with its reminder text.
- `LEVEL 2-6` or `LEVEL 7+` starts a band; its next line, if it reads as
  a P/T (`3/3`), is that level's P/T, and the rest are its abilities.
- The top-level `power`/`toughness` are the P/T before any level.
- Details: [card-format.md](card-format.md#leveler-cards),
  [templates.md](templates.md#leveler-bands-and-badges).

## Adventure

A creature with an adventure spell on a book page in the left of the text
box. Example: Bonecrusher Giant // Stomp.

```toml
name = "Bonecrusher Giant"
layout = "adventure"
mana_cost = "{2}{R}"
type_line = "Creature — Giant"
rarity = "rare"
rules_text = "Whenever this creature becomes the target of a spell, this creature deals 2 damage to that spell's controller."
power = "4"
toughness = "3"

[[faces]]
name = "Stomp"
mana_cost = "{1}{R}"
type_line = "Instant — Adventure"
rules_text = "Damage can't be prevented this turn. Stomp deals 2 damage to any target."
```

![Bonecrusher Giant](screenshots/card-types/adventure.jpg)

- The creature is the top level; the adventure is the `[[faces]]` table,
  with its own name, cost, type line (`Instant — Adventure`) and text.
- One art, the creature's.

## Transform

A double-faced card: the front transforms into the back. Example: Delver
of Secrets // Insectile Aberration.

```toml
name = "Delver of Secrets"
layout = "transform"
mana_cost = "{U}"
type_line = "Creature — Human Wizard"
rarity = "common"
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

![Delver of Secrets, front](screenshots/card-types/transform.jpg)
![Insectile Aberration, back](screenshots/card-types/transform-back.jpg)

- The back is the `[[faces]]` table. With no `mana_cost` it takes the
  front's colour and gets a colour indicator.
- The front shows a triangle mark and the back's P/T; the back is drawn
  darker, as printed. Each side is a separate image (`<card>-back.png`
  in exports), printed on the back of the front with `[print] backs =
  true` ([print-runs.md](print-runs.md#the-pdf)).

## Modal double-faced

Two sides, either of which can be played (MDFC). Example: Valakut
Awakening // Valakut Stoneforge.

```toml
name = "Valakut Awakening"
layout = "modal_dfc"
mana_cost = "{2}{R}"
type_line = "Instant"
rarity = "rare"
rules_text = "Put any number of cards from your hand on the bottom of your library, then draw that many cards plus one."

[[faces]]
name = "Valakut Stoneforge"
type_line = "Land"
rules_text = """
As Valakut Stoneforge enters, you may pay 3 life. If you don't, it enters tapped.
{T}: Add {R}."""
```

![Valakut Awakening, front](screenshots/card-types/modal_dfc.jpg)
![Valakut Stoneforge, back](screenshots/card-types/modal_dfc-back.jpg)

- Each side has a banner at the bottom left of its text box naming the
  other side's type and cost (or a land's mana ability). The app writes
  it; there's no field for it.

## Battle

A horizontal card that is defeated and transforms. Picked by `Battle` in
the type line. Example: Invasion of Tarkir // Defiant Thundermaw.

```toml
name = "Invasion of Tarkir"
mana_cost = "{1}{R}"
type_line = "Battle — Siege"
rarity = "mythic"
rules_text = """
(As a Siege enters, choose an opponent to protect it. You and others can attack it. When it's defeated, exile it, then cast it transformed.)
When this Siege enters, reveal any number of Dragon cards from your hand. When you do, this Siege deals X plus 2 damage to any other target, where X is the number of cards revealed this way. (X can be 0.)"""
defense = "5"

[[faces]]
name = "Defiant Thundermaw"
type_line = "Creature — Dragon"
rules_text = """
Flying, trample
Whenever a Dragon you control attacks, it deals 2 damage to any target."""
power = "4"
toughness = "4"
```

![Invasion of Tarkir, front](screenshots/card-types/battle.jpg)
![Defiant Thundermaw, back](screenshots/card-types/battle-back.jpg)

- `defense`: the number in the shield at the bottom right (lint
  `defense-missing` without it).
- The front is drawn sideways, as printed; the back (optional) is drawn
  as a transform card's back.

## Split

Two spells on one card, each half turned sideways. Example: Fire // Ice.

```toml
name = "Fire"
layout = "split"
mana_cost = "{1}{R}"
type_line = "Instant"
rarity = "uncommon"
rules_text = "Fire deals 2 damage divided as you choose among one or two targets."

[[faces]]
name = "Ice"
mana_cost = "{1}{U}"
type_line = "Instant"
rules_text = "Tap target permanent.\nDraw a card."
```

![Fire // Ice](screenshots/card-types/split.jpg)

- The first half is the top level, the second the `[[faces]]` table. Turn
  the card clockwise to read them.
- Mana value counts both halves; each half has its own art.
- Details: [card-format.md](card-format.md#split-cards).

## Aftermath

A split card whose second half is cast from the graveyard: the first half
upright on top, the second turned on the bottom. Example: Destined //
Lead.

```toml
name = "Destined"
layout = "aftermath"
mana_cost = "{1}{B}"
type_line = "Instant"
rarity = "uncommon"
rules_text = "Target creature gets +1/+0 and gains indestructible until end of turn."

[[faces]]
name = "Lead"
mana_cost = "{3}{G}"
type_line = "Sorcery"
rules_text = """
Aftermath (Cast this spell only from your graveyard. Then exile it.)
All creatures able to block target creature this turn do so."""
```

![Destined // Lead](screenshots/card-types/aftermath.jpg)

- `layout = "aftermath"`, or `layout = "split"` with a second half
  starting with "Aftermath" (or `split_kind = "aftermath"`).
- Read the second half with the card turned counter-clockwise.

## Fuse

A split card whose halves can be cast together, with a Fuse bar along the
bottom. Example: Turn // Burn.

```toml
name = "Turn"
layout = "fuse"
mana_cost = "{2}{U}"
type_line = "Instant"
rarity = "uncommon"
rules_text = "Until end of turn, target creature loses all abilities and becomes a red Weird with base power and toughness 0/1."

[[faces]]
name = "Burn"
mana_cost = "{1}{R}"
type_line = "Instant"
rules_text = "Burn deals 2 damage to any target."
```

![Turn // Burn](screenshots/card-types/fuse.jpg)

- `layout = "fuse"`, or `layout = "split"` with a line starting with
  "Fuse" (or `split_kind = "fuse"`). The halves' own `Fuse …` lines
  aren't drawn: the bar says it.

## Flip

Kamigawa's flip cards: the second face upside down at the bottom.
Example: Bushi Tenderfoot // Kenzo the Hardhearted.

```toml
name = "Bushi Tenderfoot"
layout = "flip"
mana_cost = "{W}"
type_line = "Creature — Human Soldier"
rarity = "uncommon"
rules_text = "When a creature dealt damage by this creature this turn dies, flip this creature."
power = "1"
toughness = "1"

[[faces]]
name = "Kenzo the Hardhearted"
type_line = "Legendary Creature — Human Samurai"
rules_text = "Double strike; bushido 2 (Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.)"
power = "3"
toughness = "4"
```

![Bushi Tenderfoot](screenshots/card-types/flip.jpg)

- One side and one art. Each face's P/T sits at the end of its type
  line. **⇋ Flip** in the preview turns the card upside down.

## Meld

Two double-faced cards whose backs are the two halves of a third card.
Example: Gisela, the Broken Blade and Bruna, the Fading Light meld into
Brisela, Voice of Nightmares. Each is a file of its own:

```toml
# card/gisela_the_broken_blade.toml
name = "Gisela, the Broken Blade"
layout = "meld"
meld_with = "Bruna, the Fading Light"
mana_cost = "{2}{W}{W}"
type_line = "Legendary Creature — Angel Horror"
rarity = "mythic"
rules_text = """
Flying, first strike, lifelink
At the beginning of your end step, if you both own and control Gisela and a creature named Bruna, the Fading Light, exile them, then meld them into Brisela, Voice of Nightmares."""
power = "4"
toughness = "3"

[[faces]]
name = "Brisela, Voice of Nightmares"
type_line = "Legendary Creature — Eldrazi Angel"
rules_text = """
Flying, first strike, vigilance, lifelink
Your opponents can't cast spells with mana value 3 or less."""
power = "9"
toughness = "10"
```

```toml
# card/bruna_the_fading_light.toml
name = "Bruna, the Fading Light"
layout = "meld"
meld_with = "Gisela, the Broken Blade"
melds_into = "Brisela, Voice of Nightmares"
mana_cost = "{5}{W}{W}"
type_line = "Legendary Creature — Angel Horror"
rarity = "rare"
rules_text = """
When you cast this spell, you may return target Angel or Human creature card from your graveyard to the battlefield.
Flying, vigilance
(Melds with Gisela, the Broken Blade.)"""
power = "5"
toughness = "7"
```

![Gisela, front](screenshots/card-types/meld.jpg)
![Gisela's back: the top half of Brisela](screenshots/card-types/meld-back-top.jpg)
![Bruna's back: the bottom half of Brisela](screenshots/card-types/meld-back-bottom.jpg)

- `meld_with`: the partner card, on both.
- The melded card is a `[[faces]]` table on one of them (its back is the
  top half); the other names it in `melds_into` (its back is the bottom
  half).
- Details: [card-format.md](card-format.md#meld-cards).

## Not drawn yet

Case, room and prototype cards have no layout of their own: a `layout`
the app doesn't know is drawn as `normal` and gets the `layout-unknown`
lint. Mutate creatures and vehicles are normal cards (a vehicle's P/T is
in the usual box). For a frame the app doesn't draw, `card_image` shows a
finished image (a scan, an MSE export) as the card
([card-format.md](card-format.md#a-card)).
