# Command line

The app's binary, `mtg-ai-set-creator`, opens a window unless its first
argument names a subcommand; the subcommands work without a window.
Arguments are parsed in `crates/app/src/main.rs` and the `*_cli.rs` files
beside it, all alike (`cli_args.rs`): flags go anywhere after the
subcommand, a flag missing its value (or followed by another flag) is an
error, and so is a flag the subcommand doesn't take. `mtg-ai-set-creator help` (or `-h`, `--help`) prints the usage
line; `--version` (or `-V`) prints what the build is, on one line, as
App ▸ About's Copy details button copies it for bug reports:

```
Card Set Creator (Beta, with AI integration) 0.1.4 (v0.1.4-beta.2, commit 4fc31b18, built 2026-12-04, beta channel, macos aarch64; not installed by the installer: updates off)
```

the app's name as the build shows it ("Beta" or "Dev" in the brackets
for those builds, none for a release;
[production-builds.md](production-builds.md#the-apps-name)); the version from `Cargo.toml`; the release tag it was built from (`dev`
for a local build); the commit; the build date (UTC); the channel
(`stable`, `beta` for a tag with a "-", or `dev`); the OS and
architecture; and whether the app updates itself
([production-builds.md](production-builds.md#automatic-updates)).
`crates/app/build.rs` records them at build time, for `src/build_info.rs`
to read: the tag from `MTG_BUILD_TAG` (else `TAG`; only one starting with
"v" counts), and `MTG_BUILD_COMMIT` (`git rev-parse --short=8 HEAD`) and
`MTG_BUILD_DATE` (today, UTC), which it works out itself: setting those
two changes nothing.

On Windows the app is a GUI program, which prints nothing to a console:
run the subcommands with `mtg-ai-set-creator-cli.exe`, next to `MTG AI Set
Creator.exe` in the Windows zip (a small console program that runs the app
with the same arguments and passes on its output and exit code;
[production-builds.md](production-builds.md#windows)). Double-clicking
it just flashes a console window: to use the app, double-click `MTG AI Set
Creator.exe`.

Who the command line is for: the app itself never needs it, and neither do
people designing a set in the window. It's for

- scripts and batch jobs: rendering or exporting every card (`render`,
  `export-cockatrice`, `export-mse`), importing a Magic Set Editor set
  (`import-mse`), print-ready PDFs (`print`), drawing the art still
  missing (`generate-art --missing`) or all of it again in an art style
  (`generate-art --all --style`), and generating or checking boosters
  (`boosters generate`, `boosters check`);
- CI and tests, which run these without a window;
- AI coding agents working in a terminal (Codex or Claude Code on a set
  folder without the app open), which edit the TOML files and use these
  to render, check and print what they made.

From a checkout, run it with `cargo run -p app -- <args>` (or
`script/run <set-dir>` for the window), or use the built
`target/debug/mtg-ai-set-creator` / `target/release/mtg-ai-set-creator`.

## Opening a set

```bash
mtg-ai-set-creator [<set-dir>]
```

Opens the set folder in a window, creating `card/` if it has none. A set
from before boosters were collated from print runs has its `print/*.toml`
(and an older `pickorder.toml`) moved to `print runs/` and `boosters/`
([print-runs.md](print-runs.md#migration)). Without an argument it opens the set used
last (the first in `recent.toml` whose folder is still there), else
the sample set from the checkout it was built in. A checkout's
`examples/sample-set`, here or from there, opens as the app's copy of
the Sample Set ([sample-set.md](sample-set.md#a-checkouts-examplessample-set)). A set another
copy of the app has open asks first
([development.md](development.md#a-set-open-in-two-apps)). More on
running and switching sets: [development.md](development.md#running).

## A set open in the app

The subcommands that change a set's files (`init`, `import-mse`,
`generate-art` without `--dry-run` or `--print-prompt`, and `runs`/`boosters` `new`, `size`,
`runs migrate` and `generate` without `--dry-run`) first look at the
set's lock ([development.md](development.md#a-set-open-in-two-apps)).
When an app has the set open they say so on stderr, then go on:

```
Sample Set is open in Card Set Creator (Dev, pid 4567); writing anyway (the app takes in the changes)
```

The window takes in files changed outside it, as it does an editor's
([features.md](features.md#live-file-watching)), so there's nothing to
refuse. Commands that only read the set or write to its `export/` folder
(`render`, `print`, `export-cockatrice`, `export-mse`, `list`, `check`,
`--dry-run`) say nothing.

## `init`

```bash
mtg-ai-set-creator init <dir> [--name <name>] [--code <code>]
```

Makes a new set project in `<dir>`: `set.toml` (with the name and code
given), `card/`, `card art/` and the full default card
template in `<dir>/template/` to edit ([templates.md](templates.md)). In
the app: File ▸ New Set… (`⌘⇧N`).

## `export-cockatrice`

```bash
mtg-ai-set-creator export-cockatrice <set-dir> [out.xml]
```

Writes a Cockatrice custom card database, by default
`<set>/export/<CODE>.xml`; cards that don't parse are skipped with a note
on stderr. In the app: Print ▸ Export to Cockatrice (`⌘⇧E`). The format:
[development.md](development.md#exporting). Cards get their
[permanent IDs](development.md#card-ids-for-cockatrice) when the set has a
history, which opening it in the app once begins.

## `import-mse` and `export-mse`

```bash
mtg-ai-set-creator import-mse <file.mse-set> <set-dir> [--conflict skip|rename|overwrite] [--no-art]
mtg-ai-set-creator export-mse <set-dir> <file.mse-set> [--stylesheet NAME] [--no-art]
```

`import-mse` reads a Magic Set Editor set into the set at `<set-dir>`: a
new set (its `set.toml` from the MSE set, and the default template, lore
folder and art styles, as `init` makes) if it has no `set.toml`, else the
set as it is. A card whose name the set has is skipped unless `--conflict
rename` ("Name (imported)") or `overwrite`; `--no-art` leaves the images
out. It prints the report: the counts, what was skipped, renamed or
overwritten, the warnings and the MSE fields kept.

`export-mse` writes the set as a `.mse-set`, with each card's art unless
`--no-art`, in MSE's `--stylesheet` (default: the set's from an import,
else `m15`); warnings and skipped card files go to stderr. In the app: File
▸ Import ▸ / File ▸ Export ▸ Magic Set Editor Set (.mse-set)…. The
mapping: [mse.md](mse.md).

## `render`

```bash
mtg-ai-set-creator render <set-dir>
```

Draws every card at 744 × 1039 (about 300 dpi) to
`<set>/export/images/<card>.png`, then rewrites the Cockatrice database
with `picurl`s pointing at them. A card the app has drawn already is read
from its disk cache (the same image) instead of drawn again. In the app:
Print ▸ Export Card Images.

## `print`

```bash
mtg-ai-set-creator print <set-dir> [<file>] [--paper a4|letter] [--bleed mm] [--gap mm] \
  [--crop-marks | --no-crop-marks] [--backs] [--quality high|standard|draft] \
  [--split-every n] [--stale-ok] [--out file.pdf]
```

Writes a booster file's or print run's PDF (or PDFs, split): its
generated print as saved, in order (boosters one after another with no
page breaks; a run's cards in sheet order), 9 cards a page at 63 × 88 mm,
by default to `<set>/export/print/<CODE>-<file>-<paper>.pdf` (a run:
`<CODE>-run-<run>-<paper>.pdf`). `<file>` is `boosters/<name>`, `"print
runs/<name>"` or just a name (a booster file first, then a run);
without it, the set's only print file (with several, it lists them and
fails). A file not generated yet is refused; one that is stale (its
recipe changed, or a print run its boosters were collated from changed
since) too, unless `--stale-ok`. A card the app has drawn already at
the size the print needs (standard and draft quality: 1×) is read from
its disk cache instead of drawn again, as `render` does: the same
image, so the same PDF. The flags override the file's `[print]`
table:

| Flag | Meaning |
| --- | --- |
| `--paper a4\|letter` | Paper size |
| `--bleed mm` | Bleed around each card, in millimeters |
| `--gap mm` | Gap between cards, in millimeters |
| `--crop-marks` / `--no-crop-marks` | Draw crop marks or not |
| `--backs` | Add mirrored card-back pages for duplex printing (double-faced cards show their backs there) |
| `--quality high\|standard\|draft` | 600, 300 or 200 dpi ([print-runs.md](print-runs.md#quality)); the file's `jpeg_quality`, if set, still applies |
| `--split-every n` | A PDF per `n` boosters (`split_every`), or for a print run per `n` pages (`split_pages`); 0: one PDF. Files get `-boosters-1-24` / `-pages-1-40` added to their names ([print-runs.md](print-runs.md#splitting)) |
| `--stale-ok` | Print a stale file as it is |
| `--out file.pdf` | Where to write the PDF (split files: their ranges added to this name) |

It prints each file written (pages, size), the total for a split job,
and the time taken. In the app: File ▸ Print… (`⌥⇧⌘P`), the Print page.

## `runs` and `boosters`

```bash
mtg-ai-set-creator runs <set-dir> list
mtg-ai-set-creator runs <set-dir> new <name> --template <template> [--sheets n] [--seed n]
mtg-ai-set-creator runs <set-dir> generate [<run>] [--reshuffle] [--dry-run]
mtg-ai-set-creator runs <set-dir> check [<run>]
mtg-ai-set-creator runs <set-dir> migrate

mtg-ai-set-creator boosters <set-dir> list
mtg-ai-set-creator boosters <set-dir> new <name> --kind <kind> [--boosters n | --fill] [--players n --per-player n] [--seed n]
mtg-ai-set-creator boosters <set-dir> generate [<file>] [--reshuffle] [--dry-run]
mtg-ai-set-creator boosters <set-dir> check [<file>]
mtg-ai-set-creator boosters <set-dir> size [<file>] <n>
```

Print runs (`print runs/`) and booster files (`boosters/`) without a
window ([print-runs.md](print-runs.md)). A `<run>` or `<file>` is a file
stem; left out, the folder's only file.

- `list`: each file with what it is (a run's copies per sheet × sheets; a
  booster file's type and count), its cards and pages, and whether it is
  not generated, out of date, collated from a run changed since, or
  edited by hand.
- `runs new`: writes `print runs/<name>.toml` (the name as a file name,
  made free) from `--template` `rare-mythic`, `uncommon`, `common`,
  `common-a`, `common-b`, `basic-lands`, `all`, `cube` or `custom`, with
  `--sheets` (default 1) and `--seed` (default a new one), generates and
  checks it. In the app: Print ▸ New Print Run….
- `boosters new`: writes `boosters/<name>.toml` for `--kind`
  `play-booster`, `draft-booster` or `classic-booster`, with `--boosters`
  (default 24) or `--fill`, `--players` and `--per-player` (sealed
  grouping), `--seed`. No runs feed it yet: `size` makes them. In the
  app: Print ▸ New Boosters… (which feeds it from the set's runs, sizing
  them when a slot has none).
- `generate`: makes the generated print afresh, as Generate/Regenerate
  does (hand edits are lost): a run from its sheet, boosters collated from
  the runs as they are on disk; `--reshuffle` writes a new seed first,
  `--dry-run` prints the file instead of writing it.
- `check`: the totals and warnings (not generated, out of date, a run
  changed since, missing cards, shortfalls, short boosters, leftovers,
  copies not from any run, bad values; a run's booster files using it);
  exits 1 when the file is not generated, stale or has missing cards.
- `boosters size`: makes or changes the runs so they fill exactly `<n>`
  boosters (missing ones from templates, added to `[sources]`), generates
  them, sets the count and collates the boosters; prints each run's
  copies, sheets and where it stops ([print-runs.md](print-runs.md#sizing-size-runs-for-n-boosters)).
- `runs migrate`: moves `pickorder.toml` and an old `print/` folder to
  `print runs/` and `boosters/`, as opening the set in the app does.

The `run` and `pickorder` subcommands of earlier versions are gone.

## `generate-art`

```bash
[MTG_ART=codex] mtg-ai-set-creator generate-art <set-dir> <card.toml> [n] [--face <n>] [--prompt <n>] [--style <id>] [--print-prompt]
[MTG_ART=codex] mtg-ai-set-creator generate-art <set-dir> --missing [--dry-run] [--parallel N] [--only <files>]
[MTG_ART=codex] mtg-ai-set-creator generate-art <set-dir> --all --style <id> [--use] [--filtered] [--only <files>] [--parallel N] [--dry-run]
```

Draws `n` (1 to 4, default 1) new versions of the card's art with the art
backend the app would pick (the art backend setting, or `MTG_ART`), written as the next free
`card art/<card>-<n>.png`; the card keeps its art (unlike the app's
Generate art, which uses the newest image). When only some of the
images fail, it writes the others and prints "1 of 4 images failed: …"
on stderr. `<card.toml>` is a path or a
file name in `card/` (`cards/` and `art/` in an older set:
[card-format.md](card-format.md#older-folder-names)). `--face 2` draws a card's second face instead (a
double-faced card's back, a split card's right half), named after that
face ([card-format.md](card-format.md#layouts-and-faces)); the art's shape
follows the face's layout (a saga's is tall, a battle's wide).
`--prompt 2` draws from the face's second art prompt when its
`art_prompt` is a list ([card-format.md](card-format.md#art-prompts));
without it, the first, as the batches always do. A number past the
list's end is an error ("--prompt 3: Ember Hound has 2 art prompts").
`--print-prompt` draws nothing: it prints the exact prompt the image
model would get, one line per image (each with its own framing when the
app frames it), then any style reference images as `reference: <path>`
([art.md](art.md#the-prompt)). Backends and their settings:
[art.md](art.md). With no image generation set up (the setting is
`auto`, or names a backend that can't run), it draws nothing and exits 1
with one line: "needs image generation: set it up in Settings ▸ AI (or
MTG_ART=placeholder for placeholders)"; `--print-prompt`, `--dry-run`
and `MTG_ART=placeholder` still work.

What it writes is committed to the set's history: one commit for a single
card, one for a batch ("Generate art for 12 cards"). Each is an agent
change by the image backend and model, asked for by the git user name in
the set's folder, else the computer's user name
([agent.md](agent.md#who-asked-and-which-ai)).

`--missing` draws one image for every card (and face) without real art
(none, only placeholders, or a missing file; not cards with a
`card_image`), `N` at a time (1 to 8, default `MTG_ART_PARALLEL` or 2;
Codex draws at most 3, so `--parallel 6` with Codex prints "--parallel 6:
Codex draws at most 3 at once; using 3" and draws 3 at a time),
and makes each its card's art. `--dry-run` only lists them, with the
backend and an estimate. Exits with 1 if any card got no art
([art.md](art.md#art-for-every-card-without-art)).

`--all --style <id>` is Set ▸ Draw All Art in a Style… without the
window ([art-styles.md](art-styles.md#draw-all-art-in-a-style)): one
image of every card face that wants art of its own, with art or without
(not cards with a `card_image`), in the art style `<id>` (its file's path
in `art styles/` without `.toml`, or a built-in's id, as for one card's
`--style`; an unknown id is an error that lists the styles).

- `--filtered` draws only the cards the set's card filter shows (the
  Filters tab's, kept as `[filter]` in `<set>/.mtg/session.toml`), so it
  picks exactly what the app's dialog would; without it, every card.
- `--use` makes each image the card's art, shown and printed, as it
  arrives (the dialog's "Use the new art right away"); a card whose image
  fails keeps its art. Without it each image is only a new version, to
  pick in the card's Art versions.
- `--parallel N`: 1 to 8 at a time, as for `--missing`.
- `--dry-run` lists the cards (stdout), then a line with the count, the
  style, the backend and its model, how many at once, the estimate (a
  range; [art.md](art.md#estimates)), whether the cards
  use their images and the filter: "filter applied: 50 of 386 cards",
  "filter not applied: all 386 cards (--filtered: 50)", or "no filter".

With Codex and more than 5 cards, a note follows the estimate: "Codex's
ChatGPT image allowance may slow a long batch to a few images per 10
minutes; the estimate updates as images arrive."

Both batches print each result as it comes, with the time left (`[3/50]
Name: card art/x-3.png · about 24 min left`, or `[3/50] Name failed: …`;
from the batch's own pace once 3 images are done and 5 minutes have
gone), then the total and the pace ("48 done, 2 failed in 2 h 31 min
(about 5 images per 10 min)"). When runs stall
([art.md](art.md#art-for-every-card-without-art)), one line says so as it
begins ("2 runs have waited 2:00 on Codex: the account's image allowance
is probably spent; no new runs start until one finishes") and one when
it ends ("a run that waited 8:12 on Codex ended; new runs start
again"). It exits with 1 if any failed, after printing the command that
draws just those again: the same batch with `--only card/a.toml,card/b.toml`
(card files, relative to the set as listed, absolute, or file names;
comma-separated). Images and card files are written as the app writes them
(through a temporary file), so an open window takes them in through its
file watcher.

## `update`

```bash
mtg-ai-set-creator update [--check] [--channel stable|beta]
```

What Help ▸ Check for Updates… does, without the window: looks in the
update feed of the channel in Settings ▸ Updates (or `--channel`; Beta
looks in Stable too), downloads a newer release and hands it to
Velopack's updater, which installs it as soon as the command has ended
(the app isn't started again). `--check` only says what it found.

```
installed: v0.1.5-beta.9 (osx-beta); looking in the beta channel from https://github.com/fc-io/mtg-ai-set-creator
HTTPS trusts the system's certificates
found v0.1.5-beta.10 in osx-beta
downloaded v0.1.5-beta.10
v0.1.5-beta.10 installs when this command has ended
```

or `up to date`. A copy that doesn't update itself (the `.zip`, the
`.dmg`'s app, the `.tar.gz`, a `.deb` or `.rpm`) only looks, and says
where the new version's installer (or package) is
([auto-updates.md](auto-updates.md#copies-that-dont-update-themselves)):

```
this copy: v0.1.5-beta.12 (not installed by the installer, doesn't update itself); looking in the beta channel from https://github.com/fc-io/mtg-ai-set-creator
HTTPS trusts the system's certificates
v0.1.6 available: https://github.com/fc-io/mtg-ai-set-creator/releases/download/v0.1.6/MtgAiSetCreator-win-stable-Setup.exe
release notes: https://github.com/fc-io/mtg-ai-set-creator/releases/tag/v0.1.6
```

Exits with 1 when the check or the download fails and 3 when this copy
doesn't update itself: without `--check`, after saying where the new
version is; with no updates at all, with the reason on stderr (a dev
build, or a build without updates). Run the installed app's binary: on macOS
`"/Applications/Card Set Creator.app/Contents/MacOS/mtg-ai-set-creator"`
(or `~/Applications/…`), on Windows
`%LocalAppData%\MtgAiSetCreator\current\mtg-ai-set-creator-cli.exe`, on
Linux the AppImage. `script/update-test` and the Update test workflow
use it ([auto-updates.md](auto-updates.md)). It goes through
`HTTPS_PROXY` and trusts the system's certificates, or `SSL_CERT_FILE` /
`SSL_CERT_DIR`'s ([auto-updates.md](auto-updates.md#networks-that-inspect-https)).

## `agent-eval`

```bash
mtg-ai-set-creator agent-eval [--backend auto|codex|claude|stub|scripted] [--model <id>] [--effort <effort>]
  [--cases <id>,…] [--tag <tag>] [--repair on|off] [--memory on|off] [--self-review on|off] [--tools on|off] [--without <part>,…] [--judge] [--compare <report.json>] [--evals <dir>] [--results <dir>]
  [--timeout <s>] [--keep] [--list]
```

Runs the agent's eval suite: each case in `evals/cases/` sends a request
to the agent backend on a copy of a fixture set and scores the answer;
prints a table and saves a JSON and a Markdown report in
`evals/results/`. A developer tool, for a checkout; real backends cost
money. Details: [agent-evals.md](agent-evals.md).

## `mcp`

```bash
mtg-ai-set-creator mcp --set <set-dir>
mtg-ai-set-creator mcp --play <play-library-dir> [--collection <folder>]
```

The agent's read-only tools for one set, as an MCP server on stdin and
stdout (JSON-RPC, a message per line), until stdin closes. The Codex and
Claude CLIs start it themselves when Let the agent look things up is on;
it isn't meant to be run by hand. With `--play`, the tools of the agent in
Constructed: `search_cards` and `read_card` over the cards of the sets of the
Play library's collection in `collections/<folder>/` (every collection's without
`--collection`), and those that read the library's decks
([agent.md](agent.md#decks)). Exits with 2 when the folder has no `set.toml` (`sets.toml`
for `--play`). Details: [agent.md](agent.md#tools).

## Developer binaries

### `card-render`

```bash
cargo run -p card_render --release --bin card-render -- <set-dir> <out-dir> \
  [--scale 1|2] [--sheet <file.png>] [--columns <n>] [--symbols <file.png>] \
  [--repeat <n>] [--art <path>] [card-file-stem …]
cargo run -p card_render --release --bin card-render -- bake-template <dir>
```

Draws every card (or the named ones, in that order) to
`<out-dir>/<stem>.png` with the set's `template/` over the default, and a
double-faced card's back to `<stem>-back.png` (on the sheet after its
front). A card that can't be read or drawn is reported on stderr and the
others are still drawn; then the command exits with an error naming
them.

| Flag | Meaning |
| --- | --- |
| `--scale 1\|2` | 744 × 1039 or 1488 × 2078 |
| `--sheet <file.png>` | Also a contact sheet of the cards at half size |
| `--columns <n>` | Cards across the contact sheet |
| `--symbols <file.png>` | Also the mana symbol test sheet |
| `--repeat <n>` | Draw each card n times and report the last, for timing |
| `--art <path>` | Draw this art (relative to the set) on every card |

`bake-template <dir>` writes the default card template into `<dir>` (how
`crates/card_render/template-default/` is made; [templates.md](templates.md#how-the-default-was-made)).

### `gen-placeholder-art`

```bash
cargo run -p card --bin gen-placeholder-art -- <set-dir> [--force] [--versions N] [card ...]
```

Draws gradient placeholder art for every card without art; `--force`
redraws all, `--versions N` also draws versions 2 to N, and card file
names limit it to those cards ([development.md](development.md#placeholder-art)).

### `mtg-sample`

```bash
cargo run -p sync --bin mtg-sample -- package <set-dir> <out-dir> <version>
cargo run -p sync --bin mtg-sample -- field <manifest.json> <key>
```

Zips a set for download as `mtg-sample-set-<version>.zip` with its
manifest, and reads a manifest's field: what `script/package-sample` and
`script/publish-sample` run ([sample-set.md](sample-set.md#publishing)).

## Environment variables

Developer overrides. Everything a user changes is in the Settings tab
(`⌘,`, [settings.md](settings.md)); each setting's variable below wins
over it when set and not empty (**environment > settings.toml >
default**), for development, tests and one-off runs. The tab marks a
value an environment variable overrides.

| Variable | What it overrides | Docs |
| --- | --- | --- |
| `MTG_AGENT` | Agent backend: `auto`, `codex`, `claude` or `stub` | [agent.md](agent.md) |
| `MTG_CODEX_BIN`, `MTG_CODEX_MODEL` | The Codex CLI and its model | [agent.md](agent.md) |
| `MTG_CLAUDE_BIN`, `MTG_CLAUDE_MODEL` | The Claude CLI and its model | [agent.md](agent.md) |
| `MTG_AGENT_TOOLS` | Let the agent look things up (`true` or `false`): its read-only tools | [agent.md](agent.md#tools) |
| `MTG_REASONING_EFFORT` | The agent's reasoning effort: `low`, `medium`, `high`, `xhigh` or `max` (Codex's `model_reasoning_effort`, Claude's `--effort`) | [agent.md](agent.md#reasoning-effort) |
| `MTG_ART` | Art backend: `auto`, `openai`, `fal`, `codex`, `mflux`, `placeholder` | [art.md](art.md) |
| `MTG_SYMBOL_MODEL` | Image model for set symbols only (`provider:model`) | [templates.md](templates.md#set-symbol) |
| `MTG_ART_PARALLEL` | Images drawn at once (a batch's cards, Codex runs; Codex at most 3) | [settings.md](settings.md#every-setting) |
| `OPENAI_API_KEY`, `FAL_KEY` | API keys for art (else the Keychain) | [settings.md](settings.md#api-keys) |
| `MTG_OPENAI_IMAGE_MODEL`, `MTG_ART_QUALITY`, `MTG_FAL_MODEL`, `MTG_CODEX_ART_MODEL`, `MTG_MFLUX_BIN`, `MTG_MFLUX_MODEL`, `MTG_MFLUX_STEPS` | Art backend settings | [art.md](art.md#backends) |
| `MTG_DEBUG_OVERLAY=1` | Start with the layout overlay on | [development.md](development.md#the-layout-overlay) |
| `MTG_RENDER_LOG=1` | Log every card image made, with times | [development.md](development.md#card-images) |
| `MTG_CARD_NAMES` | Card names for a set in another language: `set` (as the cards are drawn, the default) or `english` | [languages.md](languages.md#names-in-the-app) |
| `MTG_GITHUB_TOKEN` | The GitHub sign-in (else the Keychain) | [github.md](github.md#sign-in) |
| `MTG_GITHUB_CLIENT_ID`, `MTG_AUTO_SYNC=0`, `MTG_SYNC_DELAY` | The OAuth App's client ID (built in; also read at build time, as the default, for a fork's own), syncing by itself, minutes after the last edit | [github.md](github.md#settings) |
| `MTG_SAMPLE_REPO` | Where File ▸ Open Sample Set downloads from, and where `script/publish-sample` publishes (`owner/name`) | [sample-set.md](sample-set.md#the-source-repository) |
| `MTG_BUILD_TAG`, `TAG` (build time) | The release tag the build says it is (one starting with "v"; none: a dev build), for its name, channel and `--version`; the release workflows set `TAG` | [production-builds.md](production-builds.md#the-apps-name) |
| `MTG_UPDATES_ENABLED` (build time) | `1` builds an app with automatic updates on, `beta` only a pre-release (a tag with a "-"); the release workflows pass the repository variable of that name | [auto-updates.md](auto-updates.md) |
| `MTG_UPDATE_CHANNEL`, `MTG_AUTO_UPDATE=0`, `MTG_UPDATE_REPO` | The update channel (`stable` or `beta`), installing updates by itself, the repository whose releases they come from | [production-builds.md](production-builds.md#automatic-updates) |
| `MTG_REOPEN_LAST=0`, `MTG_RECENT_MAX` | Reopening the last set; how many recent sets are kept | [settings.md](settings.md#every-setting) |

For tests and screenshots only (not settings):

| Variable | What it does | Docs |
| --- | --- | --- |
| `MTG_SETTINGS_FILE` | Use another `settings.toml` (and keep keys in a file beside it, not the Keychain) | [settings.md](settings.md#tests-and-screenshots) |
| `MTG_KEYS_FILE` | Keep API keys in this file, not the Keychain | [settings.md](settings.md#tests-and-screenshots) |
| `MTG_RECENT_FILE` | Use another `recent.toml` | [development.md](development.md#switching-sets) |
| `MTG_PLAY_DIR` | Use another Play library folder (Play Mode's constructed decks and games, `card::play`). Without it, a run scripted by `MTG_SCREENSHOT_STEPS` uses a fresh folder of its own in the temporary folder, never the user's library | [play-mode.md](play-mode.md#where-things-are-saved) |
| `MTG_ART_TIMINGS_FILE` | Use another `art-timings.toml` (art batches' paces, for estimates) | [art.md](art.md#estimates) |
| `MTG_UPDATE_FEED` | Turn on automatic updates in any build (even one made without `MTG_UPDATES_ENABLED`) and take them from this feed: a folder `script/pack-velopack` wrote into, a URL serving one, or a GitHub repository's address. Only an app installed by Velopack updates | [production-builds.md](production-builds.md#testing-updates) |
| `MTG_UPDATE_TOKEN` | A GitHub token for reading the update feed from a private repository's releases | [production-builds.md](production-builds.md#testing-updates) |
| `MTG_LIMITED_WORKSPACE` | `1`: Play Mode ▸ Limited opens Limited's new workspace, which is still being built, in place of the old view | [development.md](development.md#play-mode-and-a-sets-files) |
| `MTG_SCREENSHOT_STEPS` | Script offscreen screenshots (`screenshot` feature). The run gets a sets folder of its own in the temporary folder, never `~/Documents/MTG Sets` | [development.md](development.md#tests) |
| `MTG_SCREENSHOT_AI` | `1`: let a run scripted by `MTG_SCREENSHOT_STEPS` look for the Codex and Claude CLIs on the `PATH` (off by default, so a screenshot run sends no requests; a path set in Settings is used either way) | [development.md](development.md#tests) |
| `UPDATE_GOLDEN=1` | Accept new golden images in `cargo test -p card_render` | [development.md](development.md#tests) |
