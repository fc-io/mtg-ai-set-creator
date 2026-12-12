<img src="resources/icon/icon-1024.png" width="96" align="right" alt="The app icon">

# Card Set Creator (with AI integration)

A native Rust app (GPUI) for designing Magic: The Gathering sets with an
AI agent. Until beta 7 it was MTG AI Set Creator; the repository, the
files and the settings keep the name `mtg-ai-set-creator`. One card is
one TOML file; the files are the truth, and the app shows them as
finished cards, edits them and follows them as they change. A set is a
folder:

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

## Download & install

There are two channels:

- **Stable** (v0.1.5, built as v0.1.5-beta.4; the links below): the newest
  tested release. The links always fetch the newest stable release.
  v0.1.5 brought the Creature and Mana cost overviews (your set against
  the goal set), Show Set Folder and Copy Set Folder Path, set.toml's
  editable Preview, read-only shared sets saying so, a menu bar on
  Windows, an About showing the build, conflicts holding back only their
  own files, and AI merge (one file or all) when an AI is set up.
- **Beta** ([v0.1.5-beta.7](https://github.com/fc-io/mtg-ai-set-creator/releases/tag/v0.1.5-beta.7)):
  the newest features before they're stable. New since beta 6: creature
  types as lore pages (`lore/creature types/`) showing their cards, with
  New Creature Type… and a "+" on the folder; a "+" on the art styles
  folder; Apply an art style to the filter's cards, and Draw All Art in a
  Style drawing the filter's cards; a Set ▸ Art submenu; Fix all sending
  the cards' texts; the agent leaving the archive alone and restoring from
  it; a smaller Windows download; no auto-closing quotes and brackets in
  editors; News tweaks. Beta 6 brought the agent's changes applying at
  once with Undo, the News overview, Duplicate Set and more. Built
  locally: its Windows app hasn't been tried on Windows yet.
  [macOS](https://github.com/fc-io/mtg-ai-set-creator/releases/download/v0.1.5-beta.7/mtg-ai-set-creator-macos-arm64.dmg) ·
  [Windows](https://github.com/fc-io/mtg-ai-set-creator/releases/download/v0.1.5-beta.7/mtg-ai-set-creator-windows-x86_64.zip)
  (no Linux build of this beta).
  It installs like stable (below) and replaces it.

The repository is private for now, so the links need a GitHub account
with access to it, signed in in the browser.

### Windows

1. **[Download for Windows (x64)](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-windows-x86_64.zip)**
2. Unzip it anywhere (right-click ▸ Extract All…).
3. Double-click `MTG AI Set Creator.exe` in the folder — that's the app.
   The other file, `mtg-ai-set-creator-cli.exe`, is only for running
   commands from a terminal or scripts ([docs/cli.md](docs/cli.md)); you
   don't need it, and double-clicking it just flashes a console window.
4. If "Windows protected your PC" appears (the app isn't signed yet),
   click More info ▸ Run anyway.

Needs Windows 10 or 11 on x64; it works without a GPU too, with Windows'
software renderer. Nothing else to install.
New sets are saved in `Documents\MTG Sets`. The first launch shows "Get
started", to connect an AI agent and GitHub.

### macOS (Apple silicon)

1. **[Download for macOS](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-macos-arm64.dmg)**
2. Open the `.dmg` and drag Card Set Creator onto Applications.
3. If macOS says it "could not verify" the app, right-click it ▸ Open ▸
   Open (on macOS 15 and later: System Settings ▸ Privacy & Security ▸
   Open Anyway). Releases built with the Apple signing secrets are
   notarised and open without asking; the release notes say which.

### Linux (x64)

1. **[Download for Linux](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.tar.gz)**
2. Unpack it and install it for your user (no root):

   ```bash
   tar xzf mtg-ai-set-creator-linux-x86_64.tar.gz
   cd mtg-ai-set-creator-*-linux-x86_64 && ./install.sh
   ```

Needs glibc 2.35 or newer (Ubuntu 22.04 and later).

Older versions, checksums (`SHA256SUMS`) and release notes:
[all releases](https://github.com/fc-io/mtg-ai-set-creator/releases).
How they're built and signed: [docs/production-builds.md](docs/production-builds.md).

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
script/bundle-mac            # target/Card Set Creator.app, with its icon, for the Finder and Dock
```

In the app, `⌘⇧N` makes a new set, `⌃R` switches between recent sets and
File ▸ Open Sample Set downloads the sample set ([docs/sample-set.md](docs/sample-set.md)).
Every subcommand (export, render, print, print runs, art):
[docs/cli.md](docs/cli.md).

Coming from Magic Set Editor? File ▸ Import / Export ▸ Magic Set Editor
Set (.mse-set)… moves sets both ways: [docs/mse-guide.md](docs/mse-guide.md).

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

## Acknowledgements

Built with [GPUI](https://www.gpui.rs),
[gpui-component](https://github.com/longbridge/gpui-component) and
[Velopack](https://velopack.io), and many other open-source crates, fonts
and icons: [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md), also in
the app under Help ▸ Open Source Licenses….

## License

Card Set Creator (with AI integration) is licensed under the
[Apache License 2.0](LICENSE). Bundled fonts and the mana symbols (glyphs
of Andrew Gioia's Mana font) are SIL OFL 1.1; all art in the repo is
generated. Magic: The Gathering is a trademark of Wizards of the Coast;
this is unofficial fan content, not approved or endorsed by Wizards.
Details: [docs/licences.md](docs/licences.md).
