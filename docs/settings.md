# Settings

The app's settings are the user's, not the set's: which agent and art
backend to use, their models, API keys, render and debug options, and how
recent sets are handled. Open them with `⌘,` (or the app menu's
**Settings…**): a Settings tab with a section each for Agent, Art,
Rendering, Recent Sets, GitHub and Advanced.

![The Settings tab](screenshots/settings.jpg)

- Every change is written at once and applied live: switching the agent
  backend changes the agent panel's header (the next message goes to the
  new one; an answer under way finishes with the old), switching the art
  backend the card sidebar's "with …" line. No restart.
- The Codex and Claude model rows are dropdowns of each CLI's models
  (asked of the CLIs, else a curated list); **Custom…** shows a field for
  any model id. Picking a model in the agent panel's header sets them
  too ([agent.md](agent.md#switching-models)).
- The Reasoning effort row is a dropdown of **Default** ("Default
  (Codex: high, from its config)", else "Default (Codex: xhigh)") and
  each effort; the header's effort button sets it too
  ([agent.md](agent.md#reasoning-effort)). It is also the Draft
  Simulator's **Default** thinking level; a draft can pick its own level
  and speed at setup
  ([play-mode.md](play-mode.md#thinking-level-and-speed)).
- **Reset** beside a value takes it out of the file, back to its default.
- The Agent and Art sections show what is in use and what is installed:
  "Codex CLI found (0.170.0), signed in with ChatGPT, image generation
  on", "Claude CLI found (2.1.311)", "mflux not installed". **Check
  Again** looks again (after `codex login`, say).
- A value an environment variable overrides says so in yellow under it
  ("Overridden by MTG_CLAUDE_MODEL=opus (environment)").
- **Open settings.toml** opens the file in a text tab; edits to it, from
  there or any editor, are taken in at once (the file is watched). Being
  outside the set, it has no History.

Code: `crates/app/src/settings/` (the model, keys, detection, watching)
and `crates/app/src/settings_view/` (the tab).

## Connecting an AI

Help ▸ **Set Up AI…** (or the empty center's **Connect an AI** card)
opens a friendlier page for the Agent and Art backends: what an AI
harness is, then the Codex CLI, the Claude Code CLI, API keys for art
(OpenAI or fal.ai) and mflux, each with the same detection as the
Settings tab, its steps and **Copy install command**. **Use this** writes
the settings (Codex, the suggested one: `agent.backend` and
`art.backend` = `codex`; Claude:
`agent.backend = "claude"`; API keys: `art.backend` = `openai`, or `fal` if
that is the only key set; mflux: `art.backend = "mflux"`), applied live like any
change here; an `MTG_*` override still wins. The page never runs an
installer: **Open Terminal** opens Terminal to run the steps, then
**Check Again**. Code: `crates/app/src/setup/`.

## The file

`settings.toml` in the user's config folder:
`~/Library/Application Support/mtg-ai-set-creator/settings.toml` on macOS
(`dirs::config_dir()` elsewhere). It holds only what was changed from
the default; the tab edits it in place, so comments and order are kept.
A file that isn't valid TOML is ignored (everything at its default) with
the error shown at the top of the tab, which then won't write over it.

```toml
[agent]
backend = "claude"
claude_model = "opus"

[art]
backend = "codex"
parallel = 3
```

## Precedence

**Environment > settings.toml > default.** Each setting's `MTG_*`
variable, when set and not empty, wins; that's for development, tests and
one-off runs (`MTG_AGENT=stub script/run`). [cli.md](cli.md#environment-variables)
lists them as developer overrides.

## Every setting

| Section | Key | Default | Env override | What it does |
| --- | --- | --- | --- | --- |
| `ui` | `zoom` | `100` | `MTG_ZOOM` | Every tab's zoom in percent (50–300): text, spacing, thumbnails and card images; `⌘+`, `⌘−` and `⌘0` change it and write it here ([shortcuts.md](shortcuts.md#zoom)) |
| `ui` | `card_names` | `set` | `MTG_CARD_NAMES` | For a set in another language: `set` names cards in card tabs, Issues, the overviews and the pickers as they're drawn (`[lang.sv]`), `english` in English; View ▸ Show Card Names in English switches and writes it here. File names stay ([languages.md](languages.md#names-in-the-app)) |
| `agent` | `backend` | `auto` | `MTG_AGENT` | `auto`, `codex`, `claude` or `stub` ([agent.md](agent.md#backends)) |
| `agent` | `codex_model` | (Codex's own) | `MTG_CODEX_MODEL` | The Codex CLI's model: a list of Codex's models, or Custom… for any id ([agent.md](agent.md#switching-models)) |
| `agent` | `claude_model` | `sonnet` | `MTG_CLAUDE_MODEL` | The Claude CLI's model: its aliases and model ids, or Custom… for any id |
| `agent` | `reasoning_effort` | (the CLI's own) | `MTG_REASONING_EFFORT` | How long the agent thinks: `low`, `medium`, `high`, `xhigh` or `max`. Default: Codex's `model_reasoning_effort` (else `xhigh`), Claude's own (no `--effort`) ([agent.md](agent.md#reasoning-effort)) |
| `agent` | `check_changes` | `true` | `MTG_CHECK_CHANGES` | Check the files each answer wrote (the card parses, new lint errors and warnings, text that doesn't fit) and ask the agent once to fix what it got wrong ([agent.md](agent.md#checking-the-agents-changes)) |
| `agent` | `review_answers` | `false` | `MTG_REVIEW_ANSWERS` | Before an answer's changes are written, send it back once in the same session to check it against the request, Oracle templating, the set's facts, the lore and the set's own checks, and write its correction instead; costs a second answer each time ([agent.md](agent.md#reviewing-answers-before-writing-them)) |
| `agent` | `ask_large_filters` | `true` | `MTG_ASK_LARGE_FILTERS` | Ask before sending five or more messages to AI for one card search. **Always Allow** turns this off. Turn it back on in **Settings ▸ Agent ▸ Ask before large card searches**. |
| `agent` | `tools` | `true` | `MTG_AGENT_TOOLS` | Let the agent look things up: read-only tools while it answers (read and search the set's cards and lore, lint and fit checks of its drafts, set facts, real cards on Scryfall), from the app's own MCP server; its changes still come only from the answer ([agent.md](agent.md#tools)) |
| `agent` | `real_card_examples` | `true` | `MTG_AGENT_EXAMPLES` | Show the agent real cards as examples: a request to design or rework cards gets 3–5 real Magic cards of the same colors, type, rarity and cost from Scryfall (cached; at most 4 seconds, none offline) ([agent.md](agent.md#real-cards-as-examples)) |
| `art` | `backend` | `auto` | `MTG_ART` | `auto`, `codex`, `openai`, `fal`, `mflux` or `placeholder` ([art.md](art.md#backends)) |
| `art` | `parallel` | `2` | `MTG_ART_PARALLEL` | Images drawn at once: a batch's cards ("Generate art for cards without art"), and Codex runs for several images (1–8; Codex uses at most 3, [art.md](art.md#codex)) |
| `art` | `openai_model` | `gpt-image-2.6-sunburst` | `MTG_OPENAI_IMAGE_MODEL` | The OpenAI Images API's model; `gpt-image-2.6-flare` is faster. Models OpenAI has shut down are replaced at launch ([art.md](art.md#backends)) |
| `art` | `openai_quality` | `medium` | `MTG_ART_QUALITY` | `low`, `medium`, `high`, `xhigh` or `max` |
| `art` | `fal_model` | `fal-ai/flux/dev` | `MTG_FAL_MODEL` | The fal.ai model |
| `art` | `codex_model` | (Codex's own) | `MTG_CODEX_ART_MODEL` | The model that calls Codex's image tool |
| `art` | `symbol_model` | (art default) | `MTG_SYMBOL_MODEL` | [Set symbol overview](templates.md#set-symbol) only: `provider:model`, e.g. `fal:fal-ai/flux/schnell`. Providers: `codex`, `openai`, `fal`, `mflux`. |
| `art` | `mflux_model` | `schnell` | `MTG_MFLUX_MODEL` | mflux's model |
| `art` | `mflux_steps` | `4` | `MTG_MFLUX_STEPS` | mflux's steps (1–50) |
| `rendering` | `render_log` | `false` | `MTG_RENDER_LOG` | Log every card image made, with times ([development.md](development.md#card-images)) |
| `rendering` | `layout_overlay` | `false` | `MTG_DEBUG_OVERLAY` | Start with the layout overlay on ([development.md](development.md#the-layout-overlay)) |
| `recent` | `reopen_last` | `true` | `MTG_REOPEN_LAST` | Started without a folder, open the set used last (else the sample set: a copy of `examples/sample-set` in a checkout, else the downloaded copy) |
| `recent` | `max` | `20` | `MTG_RECENT_MAX` | Sets the switcher and File ▸ Open Recent remember (1–100) |
| `github` | `client_id` | the app's own (`Ov23li1nv3q4Qf9BOCfZ`) | `MTG_GITHUB_CLIENT_ID` | The OAuth App "Sign in with GitHub" uses; built in, nothing to set up ([github.md](github.md#the-oauth-app-sign-in-with-github)). A fork's build with `MTG_GITHUB_CLIENT_ID` set has its own as the default. Empty: sign in with a pasted token |
| `github` | `auto_sync` | `true` | `MTG_AUTO_SYNC` | Sync shared sets by themselves: on opening and closing, after edits, every five minutes ([github.md](github.md#syncing)) |
| `github` | `sync_delay` | `2` | `MTG_SYNC_DELAY` | Minutes after the last edit a shared set syncs (1–60) |
| `sample` | `repo` | `fc-io/mtg-ai-set-creator` | `MTG_SAMPLE_REPO` | The GitHub repository (`owner/name`) whose `sample-set-v<N>` releases File ▸ Open Sample Set downloads ([sample-set.md](sample-set.md#the-source-repository)) |
| `updates` | `channel` | `stable` (`beta` in a beta build) | `MTG_UPDATE_CHANNEL` | `stable`: releases only; `beta`: pre-releases too, whichever is newer ([production-builds.md](production-builds.md#automatic-updates)) |
| `updates` | `auto_install` | `true` | `MTG_AUTO_UPDATE` | Download updates in the background and install them when the app quits; off: the status bar says when one is out, and a click downloads it |
| `updates` | `repo` | `https://github.com/fc-io/mtg-ai-set-creator` | `MTG_UPDATE_REPO` | The GitHub repository whose releases the updates come from |
| `updates` | `check` | `true` | `MTG_CHECK_UPDATES` | Look for a new version at launch and every 6 hours; off: only Help ▸ Check for Updates… looks ([auto-updates.md](auto-updates.md#copies-that-dont-update-themselves)) |
| `updates` | `offer_installer` | `true` | `MTG_OFFER_INSTALLER` | In a copy that doesn't update itself (the `.zip`, `.dmg` or `.tar.gz`): offer once a launch to install the one that does; "Don't Ask Again" sets it to `false` |
| `advanced` | `codex_bin` | (looked for) | `MTG_CODEX_BIN` | The `codex` executable |
| `advanced` | `claude_bin` | (looked for) | `MTG_CLAUDE_BIN` | The `claude` executable |
| `advanced` | `mflux_bin` | (looked for) | `MTG_MFLUX_BIN` | The `mflux-generate` executable |

Switches also take `0`/`1` in the environment. Test-harness variables
(`MTG_SETTINGS_FILE`, `MTG_RECENT_FILE`, `MTG_KEYS_FILE`,
`MTG_SCREENSHOT_STEPS`) aren't settings.

## API keys

The OpenAI and fal.ai keys aren't in `settings.toml`: the Art section
shows each as "set ✓" or "not set" with a field to paste a new one
(**Save**/**Replace**, or Enter) and **Clear**. They are stored in the
macOS Keychain (service `mtg-ai-set-creator`, account `OPENAI_API_KEY` or
`FAL_KEY`) through the `keyring` crate, which uses the Windows credential
store and, on Linux, the Secret Service (GNOME Keyring, KWallet;
[install-linux.md](install-linux.md#keys-and-the-keyring)) elsewhere. The
app never prints or shows a key.

A key is looked up in the environment (`OPENAI_API_KEY`, `FAL_KEY`;
shown as "set ✓ by OPENAI_API_KEY (environment)"), then the Keychain,
then the old `~/.config/mtg-ai-set-creator/keys.env`. At launch, keys in
that file are moved into the Keychain: each is read back from the
Keychain before its line is removed, and the rest of the file is left as
it was.

The app reads each key from the Keychain at most once a launch, however
many parts of it want the key at once. The Keychain ties an item to the
app allowed to read it; a binary rebuilt with `cargo build` or
`script/bundle-mac` (both signed ad hoc) is a new app to it, so macOS
asks once to allow access after each rebuild (**Always Allow**). An app
signed with the Developer ID stays the same app across updates
([production-builds.md](production-builds.md#signing)).

## The GitHub account

The GitHub section shows who is signed in, with **Sign In…** (the
sign-in dialog: GitHub's device flow, or a pasted token) and **Sign
Out**. The token is kept like the API keys: in the Keychain (account
`MTG_GITHUB_TOKEN`), or the test keys file; `MTG_GITHUB_TOKEN` in the
environment overrides it ([github.md](github.md#sign-in)).

## Links out of a set

A set can hold links (symbolic links, and junctions on Windows) to
folders elsewhere on the computer: your own art library linked into
several sets, or a link that came in a ZIP someone sent. Through one
that leads out of the set's folder, the app does two things only once
you allowed that link on this computer:

- **saves** there: writes, renames, moves, deletes, new folders;
- **sends or copies** what is there: to the agent (cards, lore pages,
  files referenced with @), with an art request (the card's own text,
  a style's reference images), into the set (New Art Version, Override
  Part) or into an export (the MSE set's art).

Drawing is the same either way: art behind a link is drawn on the card,
where you see it, and exported images and print sheets are drawings.
When a set opens (and when a link appears or is pointed elsewhere), a
bar below the editor names each such link with where it really leads,
and **Allow** beside each; **Not Now** puts the bar away for now. Until
a link is allowed, a save through it fails and says which link it is,
and what it held back says so too (the agent's Context ▸ lists it as
"Not sent"). A link to a place inside the set needs nothing.

An allowed link is kept here, never in the set (whose author controls
every file in it):

```toml
[[allowed_link]]
set = "/Users/ann/Documents/MTG Sets/Swedish Tales"
link = "card art"
target = "/Volumes/Art/Library"
```

`set` and `target` are real paths (links resolved), so a link pointed
somewhere else, or the set moved, asks again. Removing an entry takes
the allowance back.

## Per-set settings

There are none: what belongs to a set (its art style, its goals, its
template) is in the set's own files (`set.toml`,
[set-format.md](set-format.md)), and everything here is about the
machine and the person using it.

## Tests and screenshots

`MTG_SETTINGS_FILE` points the app at another settings file, so tests and
screenshot runs never touch the user's. With it (or `MTG_KEYS_FILE`)
set, keys are kept in a file instead of the Keychain: `MTG_KEYS_FILE`, or
`keys.env` beside the settings file, readable only by its owner (0600).
A run driven by `MTG_SCREENSHOT_STEPS` that sets neither still never
touches the Keychain (or the old `keys.env`): its keys go in
`mtg-ai-set-creator-screenshots/keys.env` in the temp folder, since a
freshly built binary asking for the Keychain is a password dialog on
every launch. Unit tests read no settings file at all.
