# Documentation

Card Set Creator (with AI integration) is a native Rust app (GPUI) for designing Magic: The
Gathering sets with an AI agent. A set is a folder: `set.toml`, one card
per TOML file in `card/`, art in `card art/`, a card template in `template/`
print runs in `print runs/` and boosters collated from them in
`boosters/`. The files are the truth; the app
shows them, edits them and follows them as they change.

Installing and running: the [README](../README.md); on Linux,
[install-linux.md](install-linux.md).

## Using the app

- [install-linux.md](install-linux.md): installing on Linux: which
  download (AppImage, `.deb`, `.rpm`, `.tar.gz`), the commands, FUSE,
  where settings live, updates, uninstalling, supported distros and
  troubleshooting (Vulkan, Wayland/X11, the keyring, the AI CLIs)
- [features.md](features.md): a tour of everything the app does, by area,
  with screenshots
- [shortcuts.md](shortcuts.md): every keyboard shortcut
- [github.md](github.md): sharing a set on GitHub and working on it
  together: signing in, sharing, opening, inviting, syncing, resolving
  changes both sides made (and how it works, for power users)
- [sample-set.md](sample-set.md): the downloadable sample set: Open
  Sample Set, Reset Sample Set…, New Set from Sample…, where it comes
  from, and publishing a new version
- [settings.md](settings.md): the Settings tab (`⌘,`): every setting,
  `settings.toml`, API keys in the Keychain, environment overrides
- [cli.md](cli.md): every command-line subcommand and flag, the developer
  binaries and the environment variables (developer overrides)
- [mse-guide.md](mse-guide.md): how to import a Magic Set Editor set and
  export a set back to MSE, step by step
- [mse.md](mse.md): Magic Set Editor (`.mse-set`) import and export: the
  dialogs, the CLI, how every field maps and what's lost

## Set files

- [card-format.md](card-format.md): the set folder, `set.toml`, every card
  field, art versions
- [set-format.md](set-format.md): set targets, goals based on another set, draft archetypes
  and lints
- [print-runs.md](print-runs.md): print runs (physical cards on sheets)
  in `print runs/`, boosters collated from them in `boosters/`, sizing,
  warnings, the tabs and the print PDF
- [print-sheets.md](print-sheets.md): how booster sets were printed and
  collated, and the "sheets" order print runs print (and are collated) in
- [pickorder.md](pickorder.md): the pick order (superseded by print runs)
- [templates.md](templates.md): card templates: the folder, every file,
  making your own frame
- [keywords.md](keywords.md): the set's own keywords in `keywords/`: the
  file, reminder text templates (plurals, numbers in words, costs, this
  creature), the Keywords page and Preview, older sets' `[[keywords]]`,
  the agent and MSE
- [lore.md](lore.md): the set's lore in `lore/`: Markdown pages, the
  Preview, links between pages and cards, templates, and the agent's help
- [languages.md](languages.md): a set in Swedish (or another language):
  `language` in `set.toml`, cards' `[lang.sv]` translations, the
  dictionary (`locales/sv.toml`), Swedish keyword reminders, what stays
  English, the agent translating the set

## AI

- [agent.md](agent.md): the agent panel, its backends (Codex CLI, Claude
  CLI, stub) and the action protocol
- [art.md](art.md): generated art: the prompt, backends (OpenAI, fal.ai,
  Codex, mflux, placeholder) and API keys
- [art-styles.md](art-styles.md): art styles: the `art styles/` folder,
  the style file format, the built-in styles, per-card overrides,
  reference images, creating a new style and drawing all art in a style

## Inside

- [development.md](development.md): setup, running, the architecture and
  project layout, saving and watching, history, the image cache, tests,
  offscreen screenshots, exporting
- [card-rendering.md](card-rendering.md): how cards are drawn, and why
- [production-builds.md](production-builds.md): the downloadable apps
  (macOS `.dmg`, Windows `.zip`, Linux AppImage, `.deb`, `.rpm` and
  `.tar.gz`), cutting a release from
  a version tag, opening the unsigned apps, signing TODOs
- [auto-updates.md](auto-updates.md): automatic updates' status and
  rollout: what's built, what's left (public releases, signing), turning
  them on, releasing once they're on

The crates depend one way, `card` ← `card_render` ← `print` ← `app` (and
`card` ← `sync` ← `app`): the model, the renderer, the PDF writer and the
GitHub sync never depend on GPUI ([development.md](development.md#architecture)).

## Project

- [AGENTS.md](../AGENTS.md): rules for contributors and coding agents
- [TODO.md](../TODO.md): the roadmap (now, later, not doing)
- [licences.md](licences.md): code, fonts, the Mana font, art, and the
  Wizards of the Coast notice
