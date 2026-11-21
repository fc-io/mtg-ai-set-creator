# mtg-ai-set-creator

A native Rust/GPUI app for designing Magic: The Gathering sets with AI.
Each set is a folder; every file in `cards/` is one card as TOML.

![The app with a card open](docs/screenshot.png)

## Features

- **Card tabs**: each card is drawn as one finished image of a printed
  card by `crates/card_render` (the same image the exports write; frame in its
  colours, mana symbols, art, rarity-coloured set symbol, rules and flavor
  text, P/T or loyalty, the legendary crown, black/white/silver/borderless
  borders), cached and scaled sharply to the screen, about real size and zoomable (`⌘+` / `⌘−` / `⌘0`), or
  shown as its TOML in an editor (`⌘E`). A Commands sidebar (`⌘⇧K`)
  lists what you can do with the card: zoom, duplicate, rename, trash,
  export it as a PNG, and agent quick actions (flavor text, art prompt,
  balance check, a variant).
  Edits save themselves, the preview follows as you type, and invalid TOML
  is reported while the last good card stays on screen.
- **Art versions**: `art/serra_angel.png`, `art/serra_angel-2.png`, … are
  versions of one card's art; the sidebar shows them as thumbnails, and a
  click makes one the card's art.
- **Project panel**: the set folder, with a filter (name, type line and
  rules text) and new, duplicate, rename and delete for cards.
- **Set overview**: card count, colours, rarities, mana curve and every
  card in collector-number order, plus renumbering.
- **Agent panel**: a chat that designs new cards and reworks existing
  ones through the local OpenAI Codex CLI (the default) or Claude Code
  CLI, or a simple stub without either ([docs/agent.md](docs/agent.md)).
- **Export**: a Cockatrice card database and print-size card images
  (744 × 1039 PNG, transparent corners).
- Changes made outside the app (another editor, git, the agent) show up
  live.

## Running

```bash
script/run                  # build and open the sample set
script/run --release        # optimised build
script/run path/to/my-set   # open another set folder (created if missing)
```

Needs Rust (edition 2024); macOS is the tested platform.

## Shortcuts

| Keys | Action |
| --- | --- |
| `⌘E` | Toggle the card tab between Preview and TOML |
| `⌘+` / `⌘−` / `⌘0` | Zoom the card preview in / out / back to 100% |
| `⌘⇧K` | Show or hide the card's Commands sidebar |
| `⌘N` | New card |
| `⌘⇧O` | Set overview |
| `⌘B` | Toggle the project panel |
| `⌘R` | Toggle the agent panel |
| `⌘⇧A` | Focus the agent's input |
| `⌘⇧E` | Export to Cockatrice |
| `⌘O` | Open a set folder |
| `⌘W` | Close the tab |
| `⌘⇧]` / `⌘⇧[` | Next / previous tab |

## Docs

- Card format: [docs/card-format.md](docs/card-format.md)
- Development: [docs/development.md](docs/development.md)
- The agent: [docs/agent.md](docs/agent.md)
- Agent/contributor rules: [AGENTS.md](AGENTS.md)

Sample cards use their real Oracle text for illustration; all art in the
repo is generated placeholder art. Magic: The Gathering is a trademark of
Wizards of the Coast; this project is unofficial and not affiliated.
