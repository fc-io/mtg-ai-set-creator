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

- **Stable** (v0.1.5, built as
  [v0.1.5-beta.8](https://github.com/fc-io/mtg-ai-set-creator/releases/tag/v0.1.5-beta.8);
  the links below): the newest tested release. The links always fetch the
  newest stable release. New since the previous stable (built as
  v0.1.5-beta.4): the new name, Card Set Creator (with AI integration);
  creature-type lore pages and New Creature Type…; the agent applying its
  changes at once with Undo, keeping going until a job is done, staying
  out of the archive and recording the set's word choices in its
  dictionary; Fix all sending the cards' texts; drawing or applying an art
  style for the filter's cards; News; renaming in place and arrow keys in
  the file tree; a keyword's reminder text drawn once per face; a Windows
  download half the size; Help ▸ Open Source Licenses…. Built and tested
  by GitHub Actions on Windows and Linux, macOS on a Mac.
- **Beta**: nothing newer than stable right now. The next beta turns on
  automatic updates for the Beta channel; its release notes say how to
  install it.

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

### Linux (x86_64 and ARM)

**Linux: see [Install on Linux](docs/install-linux.md)**: which download to
pick and how to install it, updates, and troubleshooting.

| Download | For | x86_64 | aarch64 |
| --- | --- | --- | --- |
| AppImage | most distros: `chmod +x` it and run it; updates itself | [AppImage](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.AppImage) | [AppImage](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.AppImage) |
| `.deb` | Ubuntu, Debian, Linux Mint: `sudo apt install ./<file>.deb` | [.deb](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.deb) | [.deb](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.deb) |
| `.rpm` | Fedora, openSUSE: `sudo dnf install ./<file>.rpm` | [.rpm](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.rpm) | [.rpm](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.rpm) |
| `.tar.gz` | anything else: unpack, `./install.sh` (to `~/.local`, no root) | [.tar.gz](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.tar.gz) | [.tar.gz](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.tar.gz) |

Needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora and later) and
a Vulkan driver. The AppImage, `.deb`, `.rpm` and the aarch64 files
come with the next release; until then the stable release has only the
x86_64 `.tar.gz`.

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
