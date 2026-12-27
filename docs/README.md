# Documentation

Card Set Creator (with AI integration) is an app for designing your own
Magic: The Gathering–style card sets, with an AI agent that helps design,
draw, check and translate them. This page covers the important parts and
links to the details. A tour of everything, with screenshots:
[features.md](features.md).

## Start here

A set is a folder of plain files, which you can edit in the app or in any
editor:

```
my-set/
├── set.toml       # name, code, language, default art style
├── checks.toml    # the set's own rules, run as lints (optional)
├── card/          # one card per TOML file
├── card art/      # images named after the cards
├── lore/          # the world, characters, creature types (Markdown)
├── keywords/      # the set's own keywords
├── card types/    # custom types and their counters
├── art styles/    # the styles art is drawn in
├── template/      # the card template: frames, symbols, fonts
├── print runs/    # physical cards on sheets
├── boosters/      # boosters collated from the runs
└── drafts/        # simulated drafts, picks, strategies and decks
```

- Install: the [README](../README.md#download); on Linux,
  [install-linux.md](install-linux.md).
- First steps: open the sample set (File ▸ Open Sample Set,
  [sample-set.md](sample-set.md)), connect an AI (Help ▸ Set Up AI…), make
  a card (`⌘N`) or ask the agent (`⌘⇧A`) for one
  ([Getting started](../README.md#getting-started)).
- [Compare Magic set editors](compare.md) by platform, features and booster support.
- Coming from Magic Set Editor: [mse-guide.md](mse-guide.md).

## Writing cards

A card is one TOML file in `card/`:

```toml
name = "Ember Hound"
mana_cost = "{2}{R}"
type_line = "Creature — Elemental Dog"
rarity = "common"
rules_text = "Haste\nWhen this creature enters, it deals 1 damage to any target."
flavor_text = "It follows the smell of smoke.\n—Kessa, fire warden"
power = "2"
toughness = "2"
art_prompt = "A dog made of glowing embers bounding through a burnt forest at dusk"
art_style = "classic-painterly"
```

Only `name` is required. The rules that matter most:

- **Mana symbols** go in braces: `{2}{R}`, `{X}`, hybrid `{G/W}`,
  Phyrexian `{W/P}`, `{T}` for tap. They work in `mana_cost` and
  `rules_text`.
- **One ability per line**: `\n` in a string, or a multi-line `"""…"""`
  string.
- **Italics**: text in parentheses is reminder text and is italic by
  itself; anything else goes in `<i>…</i>` (`<i>Landfall</i> — …`).
- **"This creature"**: cards refer to themselves as modern cards do
  ("When this creature enters"), not by name; the `self-name` lint
  offers the fix.
- **The frame follows the card**: the color comes from `mana_cost` and
  `type_line` (gold for two colors, land and artifact frames, a crown
  for legendary). `color`, `border` and `frame_effect` override it.
- **Flavor attribution**: a last flavor line starting with `—`
  (`—Kessa, fire warden`) is the speaker.
- **More faces** (transform, split, adventure…): `layout = "…"` and a
  `[[faces]]` table per extra face.
- **Translations**: a `[lang.sv]` table with `name`, `type_line`,
  `rules_text` and `flavor_text` in Swedish, drawn when the set's
  `language` is `sv`.

Writing and fixing card files by hand (TOML in 60 seconds, the
mistakes the app catches, your own fields like `notes` and `x_…`):
[writing-toml.md](writing-toml.md). Every field:
[card-format.md](card-format.md). Goals, archetypes, collector numbers
and lints: [set-format.md](set-format.md). The set's own checks, run
as lints: [checks.md](checks.md).

## Card types

[Define a custom type](card-types.md#custom-card-types) with a counter,
layout, combat rules and translated names, without changing the app.

Normal cards, planeswalkers, tokens, sagas, classes, levelers,
adventures, transform and modal double-faced cards, battles, split,
aftermath, fuse, flip and meld cards, each with a working example and its
rendered card: [card-types.md](card-types.md).

## Art

The art prompt says what's in the picture and the art style says how it
looks, so all of a style's cards match:

- `art_prompt = "An old fisherman mending nets on a pier at dawn"` (content only)
- `art_style = "ukiyo-e"` (24 built-in styles, or your own in `art styles/`)

Each generated image is a new version in `card art/`. Backends, API keys
and batches: [art.md](art.md). Styles: [art-styles.md](art-styles.md).

## The AI agent

The chat panel on the right (`⌘⇧A`). It works through the Codex CLI or
the Claude Code CLI you already have. It can:

- design new cards or rework the open one from a request ("a blue flyer
  that draws a card"), with Undo for each answer;
- write art prompts and draw art for one card or many;
- fix issues across the set (Fix all) and check a card's balance against
  real cards;
- write flavor text and draft and expand the set's lore;
- translate the set, using the set's own dictionary.

Details: [agent.md](agent.md).

## Lore, keywords and languages

- **Lore**: Markdown pages in `lore/` about the world, and a page per
  creature type that guides its cards' art: [lore.md](lore.md).
- **Keywords**: the set's own keywords, a file each in `keywords/`, with
  reminder text drawn on the cards: [keywords.md](keywords.md).
- **Languages**: a set drawn in Swedish (or another language), with
  `[lang.sv]` translations and a dictionary: [languages.md](languages.md)
  ([a quick look](languages.md#quick-look): switching language, a
  Swedish card and its dictionary).

## Printing and exporting

- **Print runs and boosters**: a print run is physical cards on sheets
  (`print runs/`); booster files collate boosters from runs
  (`boosters/`). Either prints as a 9-up PDF (`⌥⇧⌘P`):
  [print-runs.md](print-runs.md). How real sheets were printed and
  collated: [print-sheets.md](print-sheets.md).
- **Cockatrice and images**: Print ▸ Export writes a Cockatrice database
  and 744 × 1039 card images: [features.md](features.md#export).
- [Magic sets](magic-sets.md): add a real Magic set, with its art, from
  Scryfall.
- [Play Mode](play-mode.md): draft Booster, Sealed or Arena from your set's
  print runs, play the decks, keep constructed decks across sets, and
  [build a pick order from draft history](play-mode.md#pick-history-and-pick-order).
- **Proposed:** [Draft a custom set in Draftmancer and play it in Cockatrice](draftmancer-plan.md).
  See also [one-click export with GitHub Pages](draftmancer-github-pages-plan.md).
- **Magic Set Editor**: import and export `.mse-set` files, step by step
  in [mse-guide.md](mse-guide.md), field by field in [mse.md](mse.md).

## GitHub and sharing

Sign in from the app, share a set, open someone else's and work on it
together. The app syncs and merges, and asks in plain words when two
people changed the same card: [github.md](github.md).

## Reference

- [shortcuts.md](shortcuts.md): every keyboard shortcut
- [cli.md](cli.md): command-line subcommands (`render`, `print`,
  `generate-art`, …) and environment variables
- [settings.md](settings.md): every setting, `settings.toml` and API keys
- [card-format.md](card-format.md): the set folder and every card field
- [writing-toml.md](writing-toml.md): writing card files by hand, and
  what the app's TOML errors mean
- [set-format.md](set-format.md): goals, archetypes, collector numbers,
  lints
- [deck-format.md](deck-format.md): constructed deck files, and where the
  deck builder keeps its columns (`[layout]`)
- [templates.md](templates.md): card templates: frames, symbols, fonts,
  layouts and making your own frame
- [pickorder.md](pickorder.md): the old pick order, and where it went
  (replaced by print runs)

## For developers

- [development.md](development.md): setup, running, the architecture,
  tests and golden images
- [agent-evals.md](agent-evals.md): the agent's eval suite: running it,
  adding a case, reading the results
- [card-rendering.md](card-rendering.md): how cards are drawn, and why
- [production-builds.md](production-builds.md): the downloadable apps and
  cutting a release
- [auto-updates.md](auto-updates.md): automatic updates and how releases
  reach users
- [licenses.md](licenses.md): code, fonts, the Mana font, art, and the
  Wizards of the Coast notice
- [AGENTS.md](../AGENTS.md): rules for contributors and coding agents;
  [TODO.md](../TODO.md): the roadmap
