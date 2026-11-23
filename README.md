<img src="resources/icon/icon-1024.png" width="96" align="right" alt="The app icon">

# mtg-ai-set-creator

A native Rust app (GPUI) for designing Magic: The Gathering sets with an
AI agent. One card is one TOML file; the files are the truth, and the app
shows them as finished cards, edits them and follows them as they change.
A set is a folder:

```
my-set/
├── set.toml          # name, code, goals (presets: Invasion, Zendikar, …), art style
├── card/             # one card per file: serra_angel.toml, …
├── card art/         # images named after the cards (versions: serra_angel-2.png)
├── template/         # the card template: frames, symbols, fonts, layouts
├── print runs/       # physical cards on sheets: rare-sheet.toml, proxies-4x.toml, …
└── boosters/         # boosters collated from the runs: draft-night.toml, …
```

![A card open in Preview, with the file tree, the card's commands and art versions, and the agent panel](docs/screenshots/main.jpg)

**Full documentation: [docs/README.md](docs/README.md)**: features,
shortcuts, the CLI, the card and set formats, templates, the agent and art.

## Download

Builds for macOS (Apple silicon), Windows and Linux are on the
[releases page](https://github.com/fc-io/mtg-ai-set-creator/releases); they
aren't signed yet, so macOS and Windows warn the first time
([docs/production-builds.md](docs/production-builds.md#opening-the-unsigned-apps)).

## Requirements

- macOS (the tested platform)
- Rust (edition 2024) with cargo
- Optional: the [Codex CLI](https://github.com/openai/codex) or the
  [Claude Code CLI](https://docs.anthropic.com/en/docs/claude-code) for
  the agent ([docs/agent.md](docs/agent.md)); the Codex CLI, an OpenAI or
  fal.ai API key, or mflux for generated art ([docs/art.md](docs/art.md)).
  Without them, a stub agent and placeholder art work offline. In the
  app, Help ▸ Set Up AI… and Set Up GitHub… walk you through connecting
  them (also on the empty window).

## Build and run

```bash
script/run                   # build and open examples/sample-set
script/run --release         # optimised build
script/run path/to/my-set    # open another set folder (created if missing)
cargo run -p app -- init path/to/new-set --name "My Set" --code MYS   # a new set with the card template
script/bundle-mac            # target/MTG AI Set Creator.app, with its icon, for the Finder and Dock
```

In the app, `⌘⇧N` makes a new set, `⌃R` switches between recent sets and
File ▸ Open Sample Set downloads the sample set ([docs/sample-set.md](docs/sample-set.md)).
Every subcommand (export, render, print, print runs, art):
[docs/cli.md](docs/cli.md).

## A card

```toml
name = "Serra Angel"
mana_cost = "{3}{W}{W}"
type_line = "Creature — Angel"
rarity = "uncommon"
rules_text = "Flying\nVigilance"
power = "4"
toughness = "4"
```

The frame colour follows the mana cost and the art is the image in `card art/`
named after the card. All fields: [docs/card-format.md](docs/card-format.md).

## Shortcuts

| Keys | Action |
| --- | --- |
| `⌘⇧P` | Command palette: every command, fuzzy-searched |
| `⌘T` | Go to a card or file |
| `⌘N` | New card |
| `⌘E` | Preview / TOML |
| `⌘⇧K` | The card's Commands sidebar (lints, art versions, quick actions) |
| `⌘⇧O` | Set overview |
| `⌘⇧A` | Talk to the agent |
| `⌃R` | Switch set |
| `⌘P` | File ▸ Print…: choose boosters, a print run or all cards, and print a PDF |
| `⌘,` | Settings: agent and art backends, models, API keys ([docs/settings.md](docs/settings.md)) |

All of them: [docs/shortcuts.md](docs/shortcuts.md).

## More

- [docs/README.md](docs/README.md): the documentation index
- [TODO.md](TODO.md): the roadmap
- [AGENTS.md](AGENTS.md): rules for contributors and coding agents

## Licences

The code is Apache-2.0. Bundled fonts and the mana symbols (glyphs of
Andrew Gioia's Mana font) are SIL OFL 1.1; all art in the repo is
generated. Magic: The Gathering is a trademark of Wizards of the Coast;
this is unofficial Fan Content under the Fan Content Policy, not approved
or endorsed by Wizards. Details: [docs/licences.md](docs/licences.md).
