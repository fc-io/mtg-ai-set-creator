<img src="resources/icon/icon-1024.png" width="96" align="right" alt="The app icon">

# Card Set Creator (with optional AI support)

**Design your own Magic expansion. Print it. Draft it.**

Create custom cards, balance your set, generate realistically collated
boosters and print everything you need for draft night. With optional AI assistance at every step.

[Compare Card Set Creator with Magic Set Editor and SetForger](docs/compare.md)

![A card open in Preview, with the file tree, the card's commands and the agent panel](docs/screenshots/main.jpg)

## What it is

- **A set is a folder of plain files.** One card is one TOML file, the
  lore is Markdown, and art is image files named after the cards. Edit
  them in the app or in any editor, and the app picks up the change.

  <details><summary>What it looks like on disk</summary>

  ```
  my-set/
  ├── set.toml          # name, code, goals, default art style
  ├── card/             # one card per file: serra_angel.toml, …
  ├── card art/         # images named after the cards (versions: serra_angel-2.png)
  ├── lore/             # the world, characters, creature types (Markdown)
  ├── art styles/       # the styles art is drawn in
  ├── template/         # the card template: frames, symbols, fonts, layouts
  ├── print runs/       # physical cards on sheets
  └── boosters/         # boosters collated from the runs
  ```

  ```toml
  name = "Serra Angel"
  mana_cost = "{3}{W}{W}"
  type_line = "Creature — Angel"
  rarity = "uncommon"
  rules_text = "Flying, vigilance"
  power = "4"
  toughness = "4"
  ```

  The frame color follows the mana cost. All the fields are in
  [docs/card-format.md](docs/card-format.md).

  </details>

- **Real-looking cards.** Every card is drawn as a finished card from a
  card template you can change (frames, symbols, fonts). All the card
  types: [docs/card-types.md](docs/card-types.md).
- **Lore is a first-class citizen.** The story behind your set can be
  just as important as the cards themselves. Start with [templates for
  characters, factions, places and events](docs/lore.md#new-lore-page),
  then link your lore pages to your cards. Mention a character by name
  in a card's flavor text and that card automatically appears on the
  character's page.
- **Cards overview and filters.** See every card at a glance, and filter
  by color, type, rarity, mana value or warnings to find and work on
  just the cards you want ([docs/features.md](docs/features.md#filters)).

  <details><summary>Screenshot</summary>

  ![Cards overview filtered to green creatures](docs/screenshots/cards-overview-filter.jpg)

  </details>

- **Stats at a glance.** The Set overview counts colors, rarities, card
  types and the mana curve; the Creature overview shows power and
  toughness by mana value, and the Mana cost overview the curve and
  color balance.

  <details><summary>Screenshots</summary>

  ![The Creature overview: power, toughness and P/T against Zendikar](docs/screenshots/overview-creatures.jpg)

  ![The Mana cost overview: mana values, colored pips and cost shapes against Zendikar](docs/screenshots/overview-mana.jpg)

  </details>

- **Goals.** Base the set's goals on a real set (Zendikar, Ravnica,
  Bloomburrow, …) or set your own in `goals.toml`, and the overviews
  show where your set is under or over
  ([docs/set-format.md](docs/set-format.md#goals)).

  <details><summary>Screenshot</summary>

  ![The Set overview with goals based on Zendikar](docs/screenshots/set-goals.jpg)

  </details>

- **Print runs and boosters for Limited.** Print sheets by rarity,
  boosters collated from them as a factory does, and a PDF of the
  boosters for a draft night ([docs/print-runs.md](docs/print-runs.md)).

  <details><summary>Screenshot</summary>

  ![A booster file: each booster's cards](docs/screenshots/print-runs.jpg)

  </details>

- **Play Mode (experimental).** Draft your set (Booster, Sealed or
  Arena) against seven LLM or Non-LLM bots, play the decks on a
  paper-style table, and keep constructed decks across your sets, in a
  window of its own ([docs/play-mode.md](docs/play-mode.md)). It is for
  testing your sets, not for competitive play, and it has no network
  support for playing against others: an opponent is a bot or a person
  at the same keyboard.
- **History and sharing.** Every change is kept, with undo.
- **GitHub built in.** You don't need to know Git, only to [have it
  installed](#git). Sign in from the app with a short code, then share a
  set, open someone else's and work on it together. The app uploads,
  downloads and merges for you, and when two people change the same card
  it asks in plain words what to keep
  ([docs/github.md](docs/github.md)).
- **Print and export.** You can make print-ready PDFs of boosters, print
  runs or the whole set (9 cards to a page), export to Cockatrice and as
  card images, and import or export Magic Set Editor (`.mse-set`) sets.
- **Works without AI too.** Everything else works without an AI
  connected, with placeholder art.

## What the AI adds

- **Design cards in a chat.** Ask for new cards or changes, and they're
  applied at once, with Undo.
- **Card art.** Draw art in one of 24 art styles (or your own), and draw
  it for many cards in one batch.
- **Issues, with Fix all.** Lints catch wording and template mistakes, and
  Fix all repairs a kind of issue on every card.
- **Balance check.** Compare a card with similar real cards and get a
  verdict.
- **Flavor text and lore.** Write flavor text, draft the set's world
  from the cards, expand lore pages and check them against the cards.
- **Uses your own lore.** The agent reads the pages marked `Agent: always`
  (a wording guide, say) and the creature-type and linked pages of the
  cards it works on, so cards, flavor text and art prompts fit your
  world ([docs/lore.md](docs/lore.md#the-agent-and-lore)).
- **Translate a set** (to Swedish, say), using the set's own dictionary.
  With `language = "sv"` in `set.toml` (or Language on its Preview),
  every card is drawn in Swedish from its `[lang.sv]` table and the
  dictionary. A card tab's **SV**
  button shows that card in English (**EN**) and back; View ▸ Show Card
  Names in English names the cards in English in tabs, lists and
  pickers ([docs/languages.md](docs/languages.md#quick-look)).

  <details><summary>A Swedish card and the set's dictionary</summary>

  The same card with `language = "EN"` and `"sv"`:

  ![Giant of Hesterslid in English beside Jätten i Hesterslid in Swedish](docs/screenshots/translation-en-sv.jpg)

  The translation is a table in the card's own file (art and art
  prompt left out):

  ```toml
  name = "Giant of Hesterslid"
  mana_cost = "{4}{R}{R}"
  type_line = "Creature — Giant"
  rules_text = "When this creature enters, stonecast 3. Then stonecast 4."
  flavor_text = "Two steeples, two bells. He broke the stone pin neatly in half."
  power = "4"
  toughness = "4"

  [lang.sv]
  name = "Jätten i Hesterslid"
  type_line = "Gubbe — Jätte"
  rules_text = "När den här gubben kommer in, utför Stenkast 3. Utför sen Stenkast 4."
  flavor_text = "Två torn, två klockor. Han bröt vagnens tågsticka i två jämna delar."
  ```

  The set's own words go in `locales/sv.toml`, over the app's built-in
  Swedish (an excerpt):

  ```toml
  [types]
  Creature = "Gubbe"
  Instant = "Snabbformel"

  [reminder.this]
  "this creature" = "denna gubbe"

  [glossary]
  "battlefield" = "brädet"
  "target creature" = "targeta en gubbe"
  "exile" = "exila"
  ```

  </details>

- **Creature-type pages** describe how each creature type looks and
  behaves, and guide the art.
- **AI merge.** When two people changed the same card, the AI can merge
  the two versions.

It works with the **Codex CLI** or the **Claude Code CLI** you already pay
for, or with API keys (OpenAI or fal.ai for art). Help ▸ Set Up AI… walks
you through it. More: [docs/agent.md](docs/agent.md), [docs/art.md](docs/art.md).

## Download

| | |
| --- | --- |
| **Windows** (x64) | [Download the installer](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/MtgAiSetCreator-win-stable-Setup.exe) |
| **macOS** (Apple silicon) | [Download the installer](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/MtgAiSetCreator-osx-stable-Setup.pkg) |
| **Linux** | AppImage: [x86_64](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.AppImage) · [aarch64](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.AppImage) · [Install on Linux](docs/install-linux.md) |

Install [Git](#git), then download and install the app. It keeps itself
up to date (it downloads new versions in the background and installs them
when you quit).
[Other downloads](#other-downloads): a portable `.zip` or `.dmg`, and
`.deb`, `.rpm` and `.tar.gz` packages for Linux.

- **Stable**:
  [v0.1.7](https://github.com/fc-io/mtg-ai-set-creator/releases/tag/v0.1.7),
  built as v0.1.7-beta.15. The links always fetch the newest stable
  release. The macOS app is signed and notarized by Apple. Windows signing is on the to-do list;
  until then Windows says "Windows protected your PC" the first time
  you run a download: click More info ▸ Run anyway. Updates of an
  installed app don't ask again.
- **Beta**: [v0.1.8-beta.25](https://github.com/fc-io/mtg-ai-set-creator/releases/tag/v0.1.8-beta.25). If you installed a
  beta, you keep getting betas; switch with Settings ▸ Updates ▸
  Channel.

Older versions, checksums (`SHA256SUMS`) and release notes are on the
[releases page](https://github.com/fc-io/mtg-ai-set-creator/releases).

<details>
<summary>What's new in v0.1.7</summary>

Since the previous stable (v0.1.6, built as v0.1.5-beta.12): the agent
reading your other sets and the Sample Set and copying cards from them;
card names in the agent's answers that open the card; agent commits
that record who asked and which AI and model; art prompts that describe
only the scene, with a lint for style words; AI actions marked ✦ AI and
locked when no AI is connected; the Rules text filter (vanilla, French
vanilla); Set News grouped into cards, lore, keywords, art styles, print
runs, boosters and the template; Reopen Closed Tab (⌘⇧T, Ctrl+Shift+T);
the unknown-field lint, which spots typos in a card file's keys with a
one-click fix, and card-file errors that say which field and what it
wants; the `.zip`, `.dmg`, tarball, `.deb` and `.rpm` saying when a new
version is out; the AppImage tested on NixOS.

</details>

### Git

The app uses [Git](https://git-scm.com) for a set's history and for
sharing on GitHub. You never have to use it yourself, but it must be on
your computer (version 2.38 or newer, best 2.45 or newer):

- **Windows**: the [Git for Windows](https://git-scm.com/download/win)
  installer (its default choices are fine), or `winget install --id Git.Git`
- **macOS**: `xcode-select --install` in Terminal
- **Linux**: your distro's `git` package
  ([Install on Linux](docs/install-linux.md#git))

Without it you can still make, draw, print and play cards, but the app
keeps no history and can't share, and you don't get Set News. The app
tells you when it is missing or too old and how to get it, and goes on by
itself once it is there.

### Windows

1. Install [Git](#git) if you don't have it.
2. Run `MtgAiSetCreator-win-stable-Setup.exe`. On "Windows protected
   your PC", click More info ▸ Run anyway.
3. It installs and starts Card Set Creator, for you only (no admin
   rights). It's in the Start menu; uninstall it in Settings ▸ Apps.

Needs Windows 10 or 11 on x64. It works without a GPU too. New sets go
in `Documents\MTG Sets`.

### macOS

Install [Git](#git) if you don't have it, then open
`MtgAiSetCreator-osx-stable-Setup.pkg` and click through the installer:
it installs Card Set Creator into your own Applications folder
(`~/Applications`), without a password, and opens it.

### Linux

| Download | For | x86_64 | aarch64 |
| --- | --- | --- | --- |
| AppImage | most distros: `chmod +x` it and run it; updates itself | [AppImage](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.AppImage) | [AppImage](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.AppImage) |
| `.deb` | Ubuntu, Debian, Linux Mint: `sudo apt install ./<file>.deb` | [.deb](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.deb) | [.deb](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.deb) |
| `.rpm` | Fedora, openSUSE: `sudo dnf install ./<file>.rpm` | [.rpm](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.rpm) | [.rpm](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.rpm) |
| `.tar.gz` | anything else: unpack, `./install.sh` (to `~/.local`, no root) | [.tar.gz](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.tar.gz) | [.tar.gz](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.tar.gz) |

Needs glibc 2.35 or newer, a Vulkan driver and
[Git](docs/install-linux.md#git) (the `.deb` and `.rpm` bring it,
the AppImage and `.tar.gz` don't; Ubuntu 22.04's is too old to share
with). Tested on every release on
Ubuntu 22.04 and 24.04, Debian 12, Fedora, openSUSE Tumbleweed and
**Arch** (use the AppImage or the `.tar.gz`), and on **NixOS** with the
AppImage through `appimage-run` (see [Install on
Linux](docs/install-linux.md#nixos)). Commands, updates and
troubleshooting are in [Install on Linux](docs/install-linux.md).

### Other downloads

Portable copies and system packages. They don't update themselves:
download and install a newer one when it's out.

- **Windows** [`.zip`](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-windows-x86_64.zip):
  unzip it anywhere and double-click `MTG AI Set Creator.exe`
  (`mtg-ai-set-creator-cli.exe` is only for commands in a terminal,
  [docs/cli.md](docs/cli.md)).
- **macOS** [`.dmg`](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-macos-arm64.dmg):
  open it and drag Card Set Creator onto Applications.
- **Linux** `.deb`, `.rpm` and `.tar.gz`: in the [Linux](#linux) table.

## Getting started

1. **Start**

   The first launch opens a new, empty set, *My Set* (in
   `Documents/MTG Sets`), with **Get started** in the middle.

2. **Connect an AI (optional)**

   - Choose **Connect an AI** in Get started
   - or Help ▸ Set Up AI…

   Pick the Codex or Claude CLI.

3. **Make a card**

   - Set ▸ New Card (Mac: `⌘N`, Windows/Linux: Ctrl+N)
   - or ask the agent, View ▸ Focus Agent (Mac: `⌘⇧A`, Windows/Linux:
     Ctrl+Shift+A), for example "a blue flyer that draws a card"

4. **Explore a sample set** (optional)

   - File ▸ Open Sample Set ([docs/sample-set.md](docs/sample-set.md))

5. **Make another set** (optional)

   - File ▸ New Set… (Mac: `⌘⇧N`, Windows/Linux: Ctrl+Shift+N)
   - or File ▸ New Set from Sample… to start from a copy of the sample

Coming from Magic Set Editor? See [docs/mse-guide.md](docs/mse-guide.md).

## Working together

Sign in once with Help ▸ Set Up GitHub… (a short code in the browser;
[Git](#git) must be installed, but you don't need to know it). The app
then uploads, downloads and merges by itself
([docs/github.md](docs/github.md)).

- **Share your set**: GitHub ▸ Share on GitHub…, then GitHub ▸ Invite
  People… with their GitHub usernames.
- **Join a set someone shared**: GitHub ▸ Open from GitHub… lists the
  sets you're invited to (**Accept**) and your own; pick one and it
  downloads and opens. Without an invitation you can still open it
  read-only.

## Keyboard shortcuts

| | macOS | Windows / Linux | Menu |
| --- | --- | --- | --- |
| Command palette | `⌘⇧P` | Ctrl+Shift+P | View ▸ Command Palette… |
| Go to File… (any card or file) | `⌘P` | Ctrl+P | File ▸ Go to File… |
| New card | `⌘N` | Ctrl+N | Set ▸ New Card |
| Preview / TOML | `⌘E` | Ctrl+E | View ▸ Toggle Preview / TOML |
| Talk to the agent | `⌘⇧A` | Ctrl+Shift+A | View ▸ Focus Agent |
| Print | `⌥⇧⌘P` | Ctrl+Alt+Shift+P | File ▸ Print… |
| Settings | `⌘,` | Ctrl+, | Card Set Creator ▸ Settings… (Windows/Linux: File ▸ Settings…) |

Every command is also in the command palette. All the keys are in
Help ▸ Keyboard Shortcuts and [docs/shortcuts.md](docs/shortcuts.md).

## Reporting bugs

Bug reports are welcome: [open an issue](https://github.com/fc-io/mtg-ai-set-creator/issues/new).
Include the line from About ▸ **Copy details** (App ▸ About on macOS,
Help ▸ About on Windows and Linux), what you did and what happened, and
a screenshot if you can. Ideas for features are welcome too.

## Documentation

Start with the **[documentation home](docs/README.md)**: how a set
works, writing cards in TOML, art, the agent and printing, with links to
every doc.

- [Features](docs/features.md): a tour of everything, with screenshots
- [Cards](docs/card-format.md) and [sets](docs/set-format.md): the file formats
  ([writing cards in TOML](docs/writing-toml.md))
- [Card types](docs/card-types.md): every kind of card (transform, saga,
  leveler, split, battle…), each with an example and its rendered card
- [Lore](docs/lore.md): the world, characters and creature types
- [The agent](docs/agent.md), [art](docs/art.md) and [art styles](docs/art-styles.md)
- [Languages](docs/languages.md): a set in Swedish (or another language)
- [Keywords](docs/keywords.md): the set's own keywords
- [Card templates](docs/templates.md): frames, symbols and fonts
- [Printing](docs/print-runs.md): print runs, boosters and PDFs
- [Play Mode](docs/play-mode.md): drafts, games and constructed decks
- [GitHub](docs/github.md): sharing and working together
- [Magic Set Editor](docs/mse-guide.md): import and export
- [Settings](docs/settings.md), [shortcuts](docs/shortcuts.md) and the [command line](docs/cli.md)

## For developers

### Build and run

You need [Git](#git) (the tests run it too) and Rust (edition 2024) with
cargo. macOS is the main development platform. Linux needs
`script/install-linux-deps`.

```bash
script/run                   # build and open the sample set (a copy of examples/sample-set)
script/run --release         # optimized build
script/run path/to/my-set    # open another set folder (created if missing)
script/bundle-mac            # target/Card Set Creator (Dev).app, for the Finder and Dock
```

### Tests

```bash
cargo test --workspace
cargo fmt --all --check
```

Golden images, offscreen screenshots and the platform check are covered in
[docs/development.md](docs/development.md).

### Project layout

- `crates/card`: the model: cards, sets, lore, keywords, languages, history (no GPUI)
- `crates/card_render`: draws a card as a finished image from its template
- `crates/print`: print-ready PDFs
- `crates/sync`: GitHub sharing, merging and the sample set download
- `crates/mse`: Magic Set Editor import and export
- `crates/cli_launcher`: the Windows console stub for the subcommands
- `crates/app`: the GPUI app: workspace, agent, art, settings
- `examples/sample-set`: the sample set

Architecture: [docs/development.md](docs/development.md). Card drawing:
[docs/card-rendering.md](docs/card-rendering.md).

### Contributing

Read [AGENTS.md](AGENTS.md) first: the rules for contributors and coding
agents. The rough roadmap is [TODO.md](TODO.md); it isn't always up to
date, so check the commit log and open issues too.

### CI and releases

No workflow runs on push. The platform check and releases run from
GitHub Actions: [docs/development.md](docs/development.md#ci) and
[docs/production-builds.md](docs/production-builds.md) (builds, signing,
cutting a release), plus [docs/auto-updates.md](docs/auto-updates.md).

## License and acknowledgements

- Licensed under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE).
- Built with [GPUI](https://www.gpui.rs),
  [gpui-component](https://github.com/longbridge/gpui-component),
  [Velopack](https://velopack.io) and many other open-source crates,
  fonts and icons: [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md),
  also in the app under Help ▸ Open Source Licenses….
- The bundled fonts and the mana symbols (from Andrew Gioia's Mana font)
  are SIL OFL 1.1. All art in the repo is generated. Details:
  [docs/licenses.md](docs/licenses.md).
- Magic: The Gathering is a trademark of Wizards of the Coast. This is
  unofficial fan content, not approved or endorsed by Wizards of the Coast.
