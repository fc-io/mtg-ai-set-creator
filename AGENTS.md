# AGENTS.md

Card Set Creator (with AI integration) (`crate::APP_NAME`; MTG AI Set
Creator until beta 7) is a native Rust app on GPUI (`gpui-kit` 0.7.3)
for designing Magic: The Gathering sets with AI. A set is a folder:
`set.toml` plus one card per file in `card/*.toml` (format:
`docs/card-format.md`). The window is a Zed-style workspace (file tree
left, one tab per card, agent chat right), modeled on
`../native-forska.ai`, which has the same owner; borrow its patterns, but
keep this repo self-contained (no path dependencies on it).

The roadmap is `TODO.md`: what's in progress, what's next and what we
decided not to do. Keep it updated as you work: move an item to "Now"
when you start it, and remove it (or note what's left) when it lands.

See `docs/development.md` for running, the architecture and testing;
`docs/README.md` indexes every doc.

## Docs

`README.md` is the public front page: what the app is, what the AI adds,
download, getting started, reporting bugs, the docs index and a separate
"For developers" section. Keep it short and scannable, with no history
("until beta N", old names) and no internal notes. Details go elsewhere:

- features: a short entry in `docs/features.md` (the tour by area), with
  the details in the specific doc (`card-format.md`, `set-format.md`,
  `templates.md`, `print-runs.md`, `agent.md`, `art.md`,
  `development.md`, …) and a link to it;
- keys: a line in `crates/app/src/shortcuts/table.rs` (Help ▸ Keyboard
  Shortcuts and `docs/shortcuts.md` come from it; its tests fail without);
- subcommands, flags and environment variables: `docs/cli.md`, checked
  against `crates/app/src/main.rs` and the `*_cli.rs` files.

A new doc goes in the table of contents in `docs/README.md`. Say a thing
once and link to it elsewhere; keep relative links working.

User-facing text is American English, matching Magic's own terms (flavor
text, colorless, multicolor): UI labels, menus, tooltips, lint messages,
agent text, CLI output, docs and code comments alike (color, license,
catalog, gray, center, behavior, -ize). Keys and file formats are
American too; where the app reads input it also takes the British
spelling (the stub agent's `flavour:`, a frame color of `colourless`),
keep that.

## Where code goes

The crates depend one way: `card` ← `card_render` ← `app` (and `card` ←
`sync` ← `app`, `card` ← `mse` ← `app`).

- `crates/card`: the model, with no GPUI. Card and set (de)serialization,
  mana symbols, the project folder layout, file writes, placeholder art,
  art matched to cards by name and its versions (`art_match.rs`,
  `art_versions.rs`) and which cards have none yet (`art_missing.rs`),
  the set's keywords (`keywords/`: the files in a set's `keywords/`,
  reminder text templates, what a keyword's Preview shows;
  `docs/keywords.md`), cards in other languages (`lang/`: `[lang.sv]`
  translations, the dictionaries in `locales/` and a set's own, the
  rules text drawn; `docs/languages.md`),
  the set's history (`history.rs`, its own git repo in `<set>/.mtg/`),
  line diffs (`diff.rs`), the archive of deleted files (`archive.rs`,
  `<set>/.mtg/archive/`) and what archiving changes in other files
  (`archive_fixups.rs`).
  Anything testable without a window goes here, with its unit tests.
- `crates/card_render`: draws a card as one finished image (no GPUI),
  composed from a card template: the set's `template/` folder over the
  built-in `template-default/` (frame PNGs, symbol SVGs, fonts, text
  styles, `layouts/m15.toml`; `docs/templates.md`). Golden tests in
  `tests/golden/`. Every card the app shows or exports is its image.
  Design: `docs/card-rendering.md`. Change the look by changing template
  files (or the baker in `src/bake/`, then `card-render bake-template`),
  not by drawing in the renderer.
- Print runs (`print runs/<run>.toml`, physical cards on sheets) and
  booster files (`boosters/<file>.toml`, collated from the runs): the
  model, sheets, collation, sizing, edits, checks and migration in
  `card::print_run` (tested there; `docs/print-runs.md`).
- `crates/print`: print-ready PDFs of a run's generated print, 9-up at
  63 × 88 mm with `pdf-writer`; the layout math in `layout.rs`, tested in
  mm; what each place prints (backs included) in `places.rs`, which the
  print run and booster tabs (`card_tab/run_*.rs`) and the `print`/`runs`/`boosters` CLIs count
  with too; drawing each different card once per job at the run's
  quality, with progress and cancel, in `render.rs`; splitting into
  several PDFs in `split.rs`. No GPUI. Docs: `docs/print-runs.md`.
- `crates/sync`: sharing a set on GitHub, no GPUI (`docs/github.md`): the
  set's `.git` and syncing it by merge (`engine.rs`, `setup.rs`), the
  TOML field-level 3-way merge (`merge.rs`), the conflicts a person
  settles (`conflict.rs`), the AI merge request (`ai.rs`) and the GitHub
  API through `curl` (`github.rs`); the downloadable sample set
  (`sample/`, `docs/sample-set.md`). Tested with a local bare repository
  standing in for GitHub; never the network in tests.
- `crates/mse`: Magic Set Editor `.mse-set` import and export, no GPUI
  (`docs/mse.md`): MSE's text format, the zip, the field mapping both
  ways, unknown MSE fields kept in a card's `[mse]` table. Tested with
  real MSE files in `tests/fixtures/` (sources and licenses in its
  README) and a golden export.
- `crates/cli_launcher`: `mtg-ai-set-creator-cli.exe`, the Windows zip's
  console stub that runs the app beside it for the subcommands (std only;
  the app attaches to its console in `crates/app/src/console.rs`).
- `crates/app`: the binary `mtg-ai-set-creator`.
  - Shell (docks, tabs, status bar, watcher, actions and keys):
    `workspace/` (`mod.rs` state and behavior, `render.rs` drawing).
  - A tab's content: `card_tab/`. Cards on screen: `card_image/`
    (`card_image::view`: `card_render` images, cached and scaled per view;
    never draw a card any other way); exported images: `render.rs`.
  - The agent: `agent/` — backends implement `AgentBackend` (`agent/mod.rs`)
    and return `AgentAction`s; they never touch the UI. Each backend has its
    own file under `agent/` and is picked in `agent::choose_backend` (the
    Codex CLI by default, then the Claude CLI, then the stub); LLM backends
    share `agent/prompt.rs` and `agent/actions.rs` (`docs/agent.md`).
  - Generated art: `art/` — backends implement `ArtBackend` (`art/mod.rs`),
    one file each, picked in `art::choose_backend`; the workspace writes
    their images as art versions (`workspace/art_jobs.rs`, `docs/art.md`).
  - Settings: `settings/` (the model, `settings.toml`, env overrides, API
    keys in the Keychain, what's installed) and the tab, `settings_view/`.
    Read a value with `settings::get(Key::…)`, never `std::env::var("MTG_…")`;
    a new setting is a `Key` in `settings/values.rs` and a row in
    `docs/settings.md`.
  - Getting started: `setup/` (the empty center's welcome, the Connect
    an AI and Connect GitHub pages; `docs/features.md`, "Getting
    started") and `workspace/setup.rs` (opening its tab).
  - GitHub: `github/` (the account, the sign-in/share/open/invite dialog,
    the Resolve changes page, the AI merge) and `workspace/github.rs`,
    `workspace/sync_run.rs` (commands, when syncs run, the status bar's
    cloud).
  - Play Mode's Constructed is the same workspace on the Play library:
    `workspace/constructed/` holds only what it adds
    (`docs/development.md`, "Play Mode and a set's files"). Never give it a
    bar, panel or tab of its own; a new command is a set's unless it says
    `.both()`, `.everywhere()` (Limited too) or `.constructed()`
    (`commands/mod.rs`). Where the workspaces differ, match on
    `WorkspaceKind` (`workspace/kind.rs`). Game tabs, Game Lobby and Active
    Games (`workspace/games.rs`) serve the library and Limited's sets alike.
  - Deck builders: Limited's (`draft_view/play/builder.rs`) and a
    constructed deck's (`deck_view/area.rs`) draw their sections with
    one component, `deck_sections/`, on one layout model,
    `card::deck_columns` (columns to free places and back:
    `card::deck_free`): change columns, drags and basics there, once.
  - Colors and fonts: `theme.rs` (One Dark, as Zed and forska).
  - Read-only text people may want to copy (diffs, values, messages):
    `selectable.rs` (the agent panel has its own, `agent/panel/text.rs`).
  - Multi-line text boxes: draw a `TextareaState` with
    `textarea_keys::textarea`, never `Textarea::new`, so their keys are
    Zed's (`textarea_keys/`).
- `gpui-base` comes from our fork, fc-io/gpui-kit (`[patch.crates-io]`;
  `docs/development.md`, "Forked dependencies"): never change the fork's
  patch without updating its `FORK.md`.
- Card fields: add them to `Card` in `crates/card/src/card.rs` with
  `skip_serializing_if`, document them in `docs/card-format.md`, and draw
  them in `crates/card_render`. Unknown fields must keep round-tripping
  (`#[serde(flatten)] extra`); keep that test green.
- Sample set: `examples/sample-set`. Art there is generated: every card
  shows a Codex-drawn version (JPEG), with `gen-placeholder-art`
  placeholders kept as other versions; never add copyrighted card art.
  The app doesn't ship it: it downloads it from a GitHub release
  (`docs/sample-set.md`). **When you change `examples/sample-set`, run
  `script/publish-sample` after pushing so the downloadable sample stays
  current** (it publishes nothing if the files are unchanged).

## Files save themselves

Card files are the truth: tabs autosave (500 ms debounce, plus on tab
switch, close and quit) and the watcher takes in outside changes. Don't
add save prompts, dirty-state dialogs or manual saving.

Everything shown from a file must follow it live (`docs/development.md`,
"Watching files"). Draw images of project files with
`live_image::file_img`, never `img(path)`, which GPUI caches until quit.

## File length

Keep files under 1,000 lines (about 40 KB). An edit costs about the size
of its file, and large tool outputs count against the agent's turn limit.
If a change would take a file past 1,000 lines, first split it in a commit
of its own: move whole items into child modules (`foo/mod.rs` and
`foo/<part>.rs`, as `workspace/` is), make what they share `pub(super)`,
and re-export so outside paths stay the same. Data files (images, sample
TOML) are exempt.

## Checking changes

- `cargo build` and `cargo test` must pass, with no new warnings, and
  `cargo fmt` must leave nothing to change. CI checks nothing on push; the
  platform check (Linux, Windows, macOS, and the Linux packages on several
  distros) runs only by hand (`docs/development.md`, "CI"), so run it
  (`gh workflow run ci.yml -f os=windows`, `os=linux-packages`, …) after
  platform-specific changes. Keep macOS-only code behind `cfg` with a
  fallback.
- Set-relative paths as text (shown, in history messages, commands, git,
  TOML) always via `card::paths::rel` (or `try_rel`, `slashed`): never
  `strip_prefix(..).display()` or `.to_string_lossy()`, which give `\` on
  Windows. `card::paths::tests::set_relative_paths_use_paths_rel` scans the
  sources for it; a real filesystem path shown as is takes a
  `// slash-ok: <reason>` comment.
- User-facing text in American English (see "Docs"):
  `spelling_tests::the_apps_words_are_in_american_english` (crates/app)
  scans the crates' string literals, `README.md`, `AGENTS.md` and
  `docs/` for British spellings; a deliberate one goes in its `ALLOWED`.
- For UI changes, look at the result: run `script/run`, or take offscreen
  screenshots with the `screenshot` feature (`docs/development.md`,
  "Tests") and look at the PNGs.

## Releases and CI minutes

- Don't bump the version, push `v*` tags or start release builds unless
  Fredrik asks for a release. Normal changes just land on `main`.
- The repository is public, so GitHub's hosted runners (Linux x64 and
  arm64, Windows, macOS) are free; Fredrik is fine with testing on every
  platform. Still, no workflow runs on push or pull requests, and none
  should be added: the platform check runs by hand after platform-specific
  changes, releases only on tags. Run `cargo fmt --all --check` locally
  before pushing.
- A release (`docs/production-builds.md`, "Cutting a release"): run
  `cargo test --workspace` on the Mac and push the tag; Actions tests and
  builds Windows, Linux (x86_64 and aarch64, smoke-tested on several
  distros) and macOS and makes the release. `script/release-mac-local
  <tag>` is the fallback for macOS.
- Promoting a beta to stable = cut the next plain version (vX.Y.Z+1)
  from that beta's code with `MTG_UPDATES_ENABLED=1`; don't relabel a
  beta release as stable.

## Landing changes

Commit straight to `main` in small, logical steps and push each one
(`git push origin main`). Every pushed commit must build. Commit messages
are imperative and descriptive ("Add loyalty box to the card preview").

## Changing a set's own repository

A change to a set that lives in its own repository (a set shared on
GitHub, such as the maintainer's sets) always goes through the app's own
code, never plain `git`: clone it with `sync::setup::clone`, write and
commit through the set's history as the app does, and upload with
`sync::engine::sync`, from a throwaway example that isn't committed.
That way every such change also tests the app's syncing. Delete the
clone and the example afterwards.
