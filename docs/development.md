# Development

Building, running and testing the app, and how the code is laid out:
setup, the architecture, saving and watching files, tests and golden
images, forked dependencies and exports.

## Setup

Git (2.45 or newer for all the tests; the app runs it) and Rust (edition
2024) with Cargo on `PATH`. The build scripts use the same
Cargo as your shell, including wrappers such as `mbx`. They append
`~/.cargo/bin` as a fallback for rustup and Cargo subcommands.
The app is macOS-first; it also builds and passes its
tests on Linux and Windows (checked by CI before platform builds, "CI"
under "Tests"), but only
macOS is used so far. On Linux, `script/install-linux-deps` installs
GPUI's headers and libdbus's (Ubuntu/Debian).

## Running

```bash
script/run                    # build and open the sample set (a copy of examples/sample-set)
script/run ~/sets/my-set      # open another set folder (created if missing)
script/run --release          # optimized build
cargo run -p app -- <folder>  # the same by hand
```

Without an argument the binary opens the set used last (the first in
`recent.toml` whose folder is still there), else the sample set from the
checkout it was built in (else the downloaded sample,
[sample-set.md](sample-set.md), else a new set in `~/Documents/MTG
Sets/My Set`); a path on the command line always wins, made absolute
(an app started from Finder runs in `/`). A checkout's
`examples/sample-set` itself never opens, however it is asked for: the
app opens its copy of the Sample Set, made from it the first time, and
says so in the status bar
([sample-set.md](sample-set.md#a-checkouts-examplessample-set)). File → Open Set Folder… (`⌘O`) switches to another folder in the
same window. A set opens with the tabs it had open
last time (`<set>/.mtg/session.toml`, written as tabs open, close and
switch; `set.toml` there stands for the overview), or none.

### The app bundle and icon

```bash
script/bundle-mac                        # release build → target/Card Set Creator (Dev).app
open "target/Card Set Creator (Dev).app"  # or double-click it in the Finder
```

`script/bundle-mac` wraps the release binary in a `.app` (identifier
`com.fc-io.mtg-ai-set-creator`, the icon from
`resources/icon/AppIcon.icns`), ad hoc signed (or with the Developer ID:
[production-builds.md](production-builds.md#signing)), so it can be opened from
the Finder, the Dock or Spotlight; drag it to `/Applications` to keep it.
A build without a release tag is a dev build, and says so: "Card Set
Creator (Dev)" is the `.app`'s name, the menu bar's and the Dock's, its
icon has an orange DEV band (`resources/icon/AppIcon-dev.icns`), the
title bar shows it at the right (as `script/run` does), and the window
title, the menus, About and `--version` say "Card Set Creator (Dev, with
AI integration)", so it can't be mistaken for an installed
beta ("Card Set Creator (Beta)") or release that shares its settings and
recent sets ([production-builds.md](production-builds.md#the-apps-name)).
`TAG=v0.2.0-rc.1 script/bundle-mac` builds as that release would be
named (`target/Card Set Creator.app`).
It opens the set used last, as the bare binary does. API keys for
generated art come from the keys file there, not `~/.zshrc`
(`docs/art.md`, "API keys"). The bare binary sets the same icon in the
Dock at launch (`src/app_icon.rs`).

The icon is a Codex image (`resources/icon/source.jpg`: five landscape
wedges in the colors of Magic (sun and clouds, a water drop on waves, a
purple swirl, flame over lava, a leaf in a forest) radiating from a
bright star at the center out to the image's edges, in the sample set's
`art_style`, with each symbol well inside the edges so the rounded
corners don't cut it), masked edge to edge to a macOS rounded square on
Apple's grid (824 px in 1024) by `uv run --with pillow script/make-icon.py`, which writes
`icon-1024.png` and `AppIcon.icns` (16 to 1024 px, with `sips` and
`iconutil`), plus `icon.ico` for the Windows `.exe` (embedded by
`crates/app/build.rs`) and `icon-512.png` for Linux; `--dev` then makes
`AppIcon-dev.icns`, the icon with a DEV band, for dev builds' `.app`. Run
both again after replacing `source.jpg`. The downloadable builds (`script/bundle-mac
--dist`, `bundle-windows`, `bundle-linux`) and releases are in
[production-builds.md](production-builds.md).

### Switching sets

The sets opened lately are kept, newest first (20 by default; the "sets
remembered" setting, [settings.md](settings.md)), in
`~/Library/Application Support/mtg-ai-set-creator/recent.toml`
(`crates/app/src/recent.rs`; `MTG_RECENT_FILE` points it elsewhere for
tests and screenshots): path, name, code and when it was last opened. A
set goes to the top whenever it opens.

The set switcher (`set_switcher.rs`, after Zed's recent projects picker)
opens from the set's name in the title bar, `⌃R` or `⌥⌘O` (Zed's keys;
`⌘R` is taken by the agent dock, `⌘⇧O` by the overview), or File ▸
Switch Set…. It fuzzy-matches name, code and path; rows show the card
count and when the set was last opened, the open set is marked "open",
and sets whose folders are gone are struck through and grayed with a ×
to take them off the list (× shows on hover for the others). "Open
Folder…" and "New Set…" come last. `↑`/`↓` (or `⌃N`/`⌃P`) choose, `↵`
switches in this window, `⌘↵` (or ⌘-click) opens the set in a new
window, `Esc` or a click outside closes it. File ▸ Open Recent lists the
ten newest sets (the menus are set again when the list changes).

Switching (`workspace/switcher.rs`, `Workspace::open_project`) closes the
set cleanly first: every tab's edits are written, its tabs saved to
`session.toml`, pending history committed, the watcher dropped, a running
agent reply and art jobs canceled (the status bar then says what was
stopped). The agent panel keeps each set's chat in memory, so switching
back shows it again (until quit). A set already open in another window
is brought to the front rather than opened twice; one open in another
app asks first ([below](#a-set-open-in-two-apps)).

### A set open in two apps

Two copies of the app (`script/run`'s dev build and the installed beta,
which share the bundle identifier, `settings.toml` and `recent.toml`)
could both open one set, and both would save its files, commit its
history and sync it. So a window holds a lock on its set while the set
is open (`card::set_lock`): the system's advisory lock
(`File::try_lock`: `flock` on macOS and Linux, `LockFileEx` on Windows)
on `<set>/.mtg/open.lock`. Quitting or crashing releases it, so the file
left behind never blocks anything. Who holds it is in
`<set>/.mtg/open.toml` beside it (the app's name as its build shows it,
"Card Set Creator (Dev)", "(Beta)" or plain,
[production-builds.md](production-builds.md#the-apps-name); its
build, `dev` or the release tag; pid, computer and when), written after
taking the lock and removed before letting go; not in the locked file,
which no other process can read on Windows. `.mtg/` is in neither the
history nor GitHub sync. Taking the lock is the first thing opening a set
does, so it is where a `.mtg` that is a link is replaced by a folder of
the app's own (`card::app_dir::unlink`; the history does the same):
nothing the app writes there may land outside the set
([github.md](github.md#what-a-shared-set-never-brings)).

Messages name the holder once, with its kind of build, tag and pid:
"Card Set Creator (Dev, pid 123)", "Card Set Creator (Beta,
v0.1.5-beta.10, pid 4567)", "Card Set Creator (v0.1.5, pid 89)", and
", on studio" for another computer (`Holder::describe`). A holder named
without "(Dev)" or "(Beta)" gets its kind from its build (`dev`, or a
tag with a "-").

The windows of one app on a set share its lock
(`crates/app/src/set_lock.rs`, `claim`); the last to close the set (by
switching or closing) lets go. Opening a set another app holds
(`workspace/set_lock.rs`: `Workspace::open_project` claims the lock, then
`open_claimed` opens) asks first: "<set> is already open. It's open in
Card Set Creator (Dev, pid 123). If both have it open, both write the
same files."

- **Switch to It** brings that app to the front (on macOS, with
  `NSRunningApplication`'s `activateWithOptions:` for its pid; not shown
  on Windows and Linux, or for an app on another computer). The window
  keeps its set.
- **Open Anyway** opens it without the lock, and the status bar says
  "⚠ Also open in Card Set Creator (…)" (a click switches to it). When the
  window is next active after the other app closed the set, it takes the
  lock and the mark goes.
- **Cancel** (`Esc`, or a click outside) keeps the set that was open.

At launch (the last set from `recent.toml`, or the folder given) and in
a new window, nothing opens until that's answered: the window shows "No
set open" with Recent Sets…, Open Folder… and New Set… (and the build's
name at the title bar's right, as a set's window has it), and writes
nothing to the set (not even `session.toml`). Cancel then opens the
recent sets (without Share This Set); in a new window while the app has
others, Cancel and Switch to It close it instead.

Subcommands that change a set warn on stderr when an app has it open
([cli.md](cli.md#a-set-open-in-the-app)).

The lock is between processes on one computer: on a network drive it may
not reach the other computer, and two computers share a set through
GitHub ([github.md](github.md)). An app built before the lock takes
none, so it neither asks nor is seen.

Tests: `card::set_lock` (a second handle refused, in the same process
too; released on drop and when a child process holding it is killed;
`open.toml`), `crates/app/src/set_lock.rs` (windows sharing a lock, the
command line's warning) and `workspace/set_lock_tests.rs` (the question
on switching, Cancel, Open Anyway and the lock taken back; the window at
launch; `Esc`). The other app there is a second handle in the test's
process, which the system refuses as it would another process's.

### Play Mode and a set's files

Play Mode (`workspace/drafts.rs`, `PlayMode`) is one window for the app, not
a set's: it opens with or without a set open (the "No set open" window's
menus have it too), and editors switching or closing sets don't close it. It
shows one of two workspaces whole (`PlayMode::mode`): Constructed's
(`drafts/constructed.rs`), made with the window if there is a Play library,
or Limited's (`drafts/limited.rs`), made when it is first shown.
`PlayMode::go` switches and hides the other's game tables. What Limited's
status bar says for as long as it is so (no library; edits Constructed kept,
told until Constructed has shown them: `deck_view::notices_told`) is
`workspace/limited/status.rs`. The sets it knows, those added to Limited
and the constructed collections, decks and games are in the **Play library**
(`card::play`, `play_library.rs`; `MTG_PLAY_DIR`). Libraries
from before collections are moved over when opened (`card::play::layout`,
`carry`, `migrate`).

Limited's pages (`draft_view/`) are parts (`draft_view/pane.rs`, `Part`): the
lobby, the draft table, the deck builder, the results, the replay, the pick
order and the set analytics. `DraftView::open_part` makes a view of one for
a pane, sized by the pane (`DraftView::room`, never
`viewport_size`). An event open in panes has one owner, its desk, which
holds the draft, the undo steps and the bots' job: a pane changes the
event with `on_desk` only, never its own copy, so two panes on one event
can't fork it. Opening the event again finds the desk, and the last pane
to go stops its bots. The games are no pane's: `DraftEvent::Games` asks
for the set's Game Lobby tab (`workspace/games.rs`). The panes are the tabs of Limited's workspace, below.

The pick order (`draft_view/pick_order.rs`) fills its room with a gpui
`list`, a table or the Cards overview's grid; the rankings are kept until
the history is read again (`DraftView::ranked`). Its card filter is a
`FilterState::of_drafts`: saved nowhere, and without the parts that ask
about the set's files (lints, art, review). Set analytics is
`draft_view/analytics.rs`, `insights.rs` and the Balance test
(`batch.rs`). When `store::load` fails, both show `analytics::Unread` in
place of a ranking.

Constructed is not a view of its own but the editor's `Workspace` on the
Play library (`workspace/constructed/`, `Workspace::constructed`): the
title bar, sidebar, search, tabs, panes, sub-tabs, card sidebar, agent
panel, status bar, zoom, keys and session are the same code, and
`constructed_and_an_editor_window_have_the_same_layout` compares where
they are drawn. `Workspace::constructed` (a field, `None` in an editor)
holds what it adds. Where the two differ:

- `Workspace::build` makes either; an editor then takes a set's lock,
  registers its window and opens the set (`open_claimed`), Constructed
  reads the library (`open_library`). Play Mode's window (`PlayMode`)
  shows the workspace whole, and watches and commits the library.
- Which of them a workspace is, is its `WorkspaceKind` (`workspace/kind.rs`):
  `Set`, `Constructed` or `Limited` (`workspace/limited/`, below). Shared code
  asks `kind()`, or `is_set_editor()` for what only a set does, and never
  whether some kind's data is there. The kind's `title()` heads the sidebar
  ("Set Creator", "Constructed", "Limited").
- `render.rs` hooks up a set's actions (`set_actions`) or Constructed's
  (`constructed_actions`); the rest are both's. A `Command` is a set's
  unless it says `.both()` or `.constructed()` (`commands::Place`), so a
  new command of a set's never shows in Constructed's menus or palette.
  Limited has only what says `.everywhere()` or `.and_limited()`, and its
  own menu (`.only_limited()`).
- The tree's rows are `constructed::library_entries` instead of the
  folder's, drawn on the same `tree_row_base`; `tree_filter::Index::of`
  indexes them for the search and Go to File. A collection's card overview
  and Collection overview are virtual rows (`Virtual::FormatCards`,
  `Virtual::Decks`); the latter (`constructed_view/decks_overview.rs`) counts
  with `DeckFacts`, as the agent does, and is read again whenever
  `take_library` has the library anew (when only `sets.toml` changed, only
  if its decks' summaries or its collection did).
- The library is read again (`read_library`: the sets, the collections, and
  each deck summed up against only the cards it names, `Library::all_decks`)
  at once after an action here (`library_edited`), and in the background
  when its files change or a Magic set comes (`constructed/reads.rs`): one
  read at a time, and while only sets come, at most every 2 s and once
  after the last. An import never waits for it. The sets it brings are
  written to `sets.toml` at once and committed together once they stop
  coming (`Library::know_set_uncommitted`, `commit_sets`), or as the window
  closes. A `format.toml`'s page keeps what it shows and takes it from
  `take_library`, never reading its files as it draws.
- Game tabs, **Game Lobby** and **Active Games** are in
  `workspace/games.rs`, for the library's games and for a set's: a
  `GamePlace` each, one (the library) in Constructed, one per added set in
  Limited (`show_games_of`, called before the session is restored). A set's
  lobby offers quick decks and its own events' builds, and its games stay in
  its `games/`; Active Games is read from them, with nothing new written to
  the set. What such a tab asks of its window is a `LimitedEvent`
  (`workspace/drafts/limited.rs`).
- **Limited** is `workspace/limited/`. Its tree has the sets a person added and
  no others: `in_limited` on a set in the Play library's `sets.toml`, beside
  its code and folder, so nothing is written in the set and collaborators
  don't see it. The first time, known sets with drafts or games are added by
  themselves (`add_played_sets`); `unseen-sets` in its folder names those that
  were missing then, looked at once they are back. An editor leads to it with
  `show_set` or `simulate_in`, which add the set first. A row or tab is known by its path in its set (`Spot`): an
  event's is its file, the rest are only names. A tab is a `LimitedPage`
  around a `DraftView::open_part`; a lobby's becomes the event it starts. An
  event's is one tab with four views (`draft_view/event_tab.rs`: Draft, Deck,
  Results, Replay), its bar and sidebar those of a card's tab
  (`card_tab/toolbar.rs`, `sidebar.rs`). What can be done with it is one
  list, `EventCommand` (`draft_view/commands.rs`): the Commands sidebar, the
  Limited menu and the palette all ask `can` and go through `run_command`.
  Closing an event's last tab lets go of its desk, which stops its bots;
  opened again, LLM bots wait for Resume Bots, so that no tab that comes back
  costs anything. A
  set's events are read in the background once its folder is open
  (`draft_view/event.rs`, one file at a time, so a broken one is named and
  hides nothing). The session is in the library's `.mtg/limited/`, or a
  temporary folder without a library, with each Pick order's filter in
  `pick-order.toml` beside it (`filters/kept.rs`, by the set's code). Files
  changed on the disk come in through `limited_disk_changed`, which leaves
  out what the workspace wrote itself; who watches is below. Go to File is
  `limited/finder.rs`: the pages, events, builds and unfinished games of
  every added set.
- A deck and a `format.toml` are `CardTab`s with a `PlayTab`
  (`card_tab/play.rs`): the Preview is a `DeckView` (one per open deck,
  shared by its tabs) or a `FormatPage`. A deck's `DeckView` writes its
  file, never over another window's save, so its tab doesn't: typed TOML
  that reads becomes the deck, and a change of the deck goes back into the
  editor.
- The agent's context is the library (`AgentContext::play`, built in
  `constructed/agent.rs`), with instructions and actions of its own
  (`agent/play/`, [agent.md](agent.md#decks)). An answer's changes are
  `card::play::PlayChange`s, which `Library::apply` writes and
  `Library::undo` takes back, only ever the library's own files; the
  workspace saves the open decks before (`DeckView::settle`), has their
  tabs follow after, and refuses a set's actions.
- Limited's agent (`agent/limited/`, `workspace/limited/agent.rs`) is told of
  a draft only through `Draft::your_side`, which has nothing the table hides;
  never put a `Draft` as read from its file in `LimitedContext`. Its
  changes are `DeckStep`s, made by `draft_view::edit_event_deck` as one step
  of the event's own undo.
- A deck is flagged and reviewed by the cards' code (`workspace/flags.rs`,
  `reviews.rs`, `card_tab/review_view.rs`, `flag.rs`), which asks
  `CardTab::has_review` and `is_flagged`, not whether the tab is a card.
  Only the flag's writing differs: the deck's edits are saved first
  (`Workspace::settle_deck`), `Library::flag_deck` changes the file and
  the preview rereads it. Whatever changes which decks a collection has, or
  their paths, goes through `Library::threads` and `follow_threads`, so
  the threads follow.

Cards dragged from an overview (`constructed_view/overview.rs`) are a
`deck_view::area::PoolDrag`, which a deck's row in the tree and each
section of a deck's preview take, as they take a preview's cards
(`deck_view::area::Drag`).

Which cards are selected is the view's (`deck_sections/select.rs` for both
deck builders, `constructed_view/overview/select.rs` for the overview,
where only the rows in view are drawn). A copy goes by its section, its
slot and which of the slot's copies it is, in the layout's order, so a
change that moves copies says where they are after:
`DeckFile::move_copies` and `Draft::move_copies` (`decks_group.rs`,
`draft/layout/group.rs`) do a group's move as one change that keeps every
card, or fail. Any other change of the cards ends the selection.

Each section draws inside a frame with a pan and a zoom of its own
(`deck_sections/eye.rs`): `columns.rs` and `free.rs` lay everything out in
numbers, at 100% of the section's zoom, and `Seen` turns a place into where it
is drawn, so what is out of the frame isn't drawn at all. The zoom is one
that makes a card whole pixels wide, so its image is sharp. A dragged card's
place is worked out the other way (`free::Field::place`). What GPUI defers
isn't cut off by the frame: use `eye::over`. Space is taken by a keystroke
interceptor, wherever the focus is, but over a section only.

The empty places of a section in columns (`deck_sections/grid.rs`) have no end
and are never made ahead: `Grid` works out which columns and rows are in the
frame, numbers below 0 being left of and above the cards, and `Slots` paints
those in one element and finds the one under the pointer for a drop
(`At::now`). Tests find them as elements named `main-empty-<row>-<column>`,
which only a test build has. A drop before the first column or row puts empty
ones first (`card::deck_rows::open`), and `Eyes::landed` moves the view as
far, so nothing else moves; the step keeps how far (`card::steps::Shift`), for
undo.

A section that fills the window (`deck_sections/expand.rs`) is the same section
drawn by the same code, with an eye of its own and the height it is measured
to have; the page's eye and scroll aren't touched. `Workspace::expanded_deck`
asks at every draw whether the deck is still the active tab's preview, and
else puts it back, so no way of opening something needs to know of it. A new
command on something the section hides goes in
`Workspace::back_to_the_page_first`.

Which card is under the pointer is read from what was drawn
(`deck_sections/under.rs`), after each frame as after each move of the
pointer, never kept from enter and leave events: the agent, an undo, a sync
or a scroll changes a deck under a still pointer. The − and +, Delete, the
popup beside the pointer (`deck_sections/hover.rs`) and the sidebar's card
all go by it. A tooltip in a deck area is `deck_sections::tip`, which shows
none over an open menu. Where a dragged card is held (`deck_sections::Grab`)
is one record that its ghost is drawn by and a drop in a free section placed
by.

Undo (`card::steps::Steps`) keeps the cards of a deck at each step
(`DeckFile::cards`, `Draft::arranged`), not its file, and forgets steps that
don't lead to the cards shown. `DeckView::edit` and `DraftView::change`
make the steps, so a new way to change a deck goes through them and has
undo. A constructed deck's are kept by the workspace, by key
(`Constructed::steps`), and follow the deck when it moves; Undo Move or
Copy, Undo Import and an answer's Undo are other things and touch none of
them. The keys are the text fields' actions (`input::Undo`, `Copy`, …) bound
in the builders' contexts, so the Edit menu and the focus decide.

Tests: `workspace/limited/tests.rs` and `limited/tests/` (Limited's workspace), `workspace/games_tests.rs` and `workspace/constructed/games_tests.rs`
(game tabs), `workspace/constructed/tests.rs`
(the shell, search, sub-tabs, menus, session, drags and renames),
`card_steps_tests.rs` and `card_select_tests.rs` (undo and several cards
beside tabs, the sidebar and moves),
`agent_tests.rs` beside it (the agent), `reviews_tests.rs` (flags and
review threads),
and `deck_view/tests/`.

The sets added to Limited are each watched by Play Mode all the time
(`workspace/drafts/routes.rs`, `watch_added`), also while an editor has one
open, whose own reports are then left out
(`drafts::limited::set_files_changed`): so nothing is taken in twice, nor
lost as an editor opens or closes. Whose history gets what is played in one
is decided when a file is committed:

- An editor with the set open: `LimitedEvent::Changed` goes to its
  `schedule_history_commit` (which schedules GitHub sync too), and Edit Card
  opens there. Closing that editor commits at once what waits
  (`Workspace::editor_closed`).
- None: Play Mode commits its `drafts/`/`games/` writes with
  `card::play::commit_set_files` once they settle (`history::commit_due`),
  handing them to an editor that opened the set meanwhile instead. It
  never takes the set's lock; an app holding it commits them itself. Edit
  Card opens the set in an editor first (an empty editor window's, else a
  new window, with the lock question if another app has it), then the
  card.

The library has its own watcher and commits (`Library::commit`). Tests:
`workspace/drafts/tests/watching.rs` (Limited's sets watched),
`workspace/drafts/tests.rs` (every way in, one window for two editors, both
routes, the hand-over, an editor closing, the library, constructed games),
`workspace/limited/tests/places.rs` (where everything of the old Limited
window went), `draft_view/tests.rs` (sources, bots, closed drafts),
`draft_view/lobby_tests.rs` (the Draft Lobby) and
`draft_view/blocked_tests.rs` (what stops an event, each with its button).

## Shortcuts

Every shortcut is one line in `crates/app/src/shortcuts/table.rs`. Help ▸
Keyboard Shortcuts (`shortcuts/page.rs`, one window for the app) and the
tables of [shortcuts.md](shortcuts.md) are made from it; after a change run
`UPDATE_SHORTCUTS=1 cargo test -p app shortcuts`, which
writes the doc. Its tests (`shortcuts/tests.rs`) fail when a binding of the
keymap (`workspace::bind_keys`) isn't in the table or one in it isn't
bound, when a key, a held modifier, a double or middle click or a pinch
that the source handles by itself (`on_key_down`, `event.modifiers()`…) has
no row naming that file, and when a command isn't called what its menu
calls it. `NOT_SHORTCUTS` and `PLAIN` there are the exceptions, each with
its reason. What the scan can't see: the component library's mouse
handling, a plain Enter or Tab a text field sends as an event, and a plain
drag or scroll.

The status bar's "☰ Project" and "✦ Agent" toggle the docks too, and the
Preview / TOML switch sits in each card tab's toolbar.

The preview draws a card 360 points wide at 100%, about a real card's
size on screen, centered, times the window's zoom ([Zoom](#zoom)), and
scrolls when zoomed past the pane. The card is `card_render`'s image of
it ("Card images" below), drawn again 150 ms after the last keystroke in
the TOML view.

In a narrow pane (a split, `card_tab/fit.rs`) the card at 100% is no
larger than fits beside the sidebar with 32 points round it, keeping its
shape (`zoom::fit_width`, turned or not); the zoom multiplies that
(`zoom::shown`), so zoomed in it can be larger than the pane, which
scrolls. The tab measures its body as it draws and draws again when that
changed.
The sidebar hides itself in a pane narrower than its width plus 312
points (560 by default); its toggle (`⌘⇧K`) still shows it there, in that
tab only, without changing whether it is open in wide panes. The toolbar
folds as the tab narrows (`fit::ToolbarFit`): first "◨ Commands" becomes
an icon, then the views a "Preview ▾" menu.
The print preview's pages fit the pane's width the same way, and the set
overview shows one column of smaller cards in a pane too narrow for one,
and its panels flow into fewer columns (`set_overview/flow.rs`: 1 below
520 points at 100%, 2 below 900, 3 below 1300, else 4), wide tables
scrolling sideways inside their panels.
Each card tab can turn its preview a quarter at a time (`⌥⌘→` / `⌥⌘←`,
the sidebar's Rotate clockwise / counterclockwise; `card_tab/rotation.rs`):
a card on its side is as wide as it was tall, at the same zoom, and fits
the pane the same way. The turn is the tab's own and isn't saved; the
image is turned in memory (`card_image/turn.rs`, GPUI draws images only
upright), and the layout overlay is drawn upright only.

The tab's toolbar (`card_tab/toolbar.rs`) has the Preview / TOML /
History switch (`⌘E`), the side and "◨ Commands" on the right, and only problems besides: a
TOML error, a failed write, or a file deleted outside the app (with its
banner). The file's path and "Saved" aren't shown: the file saves itself
("Saving" below), and the status bar says "<file> saved" after a write.

### The layout overlay

For tuning the layout (`template/layouts/m15.toml` in a set, or the
default's `crates/card_render/template-default/layouts/m15.toml`; the
overlay outlines the boxes of the card's layout in the set's template) by eye: turn on "Layout overlay at
launch" in Settings (`MTG_DEBUG_OVERLAY=1`), or press `⌥⌘⇧L` ("Toggle layout overlay", in no
menu). The preview then outlines every box of the layout with its name
(at a corner of the box, inside or out, where it overlaps no other name;
a name with no such place shows while hovering its box),
and if `<set>/reference/<card file name>.png` exists (a scan of a real
card, 744 × 1039 or any size of the same shape; keep scans out of git),
lays it over the card at 50% opacity; `⌥⌘[` and `⌥⌘]` change that by 10%
(the caption under the card shows the opacity only then).

### The card sidebar

Right of the preview, a card tab has a sidebar (toggled with `⌘⇧K` or the
toolbar's "◨ Commands"; the TOML view hides it). At the top, "Lints"
lists what `card::lint` finds in the card, worst first
(`docs/set-format.md`, "Lints"); a lint with a fix has a button that
applies it to the TOML, changing only the fields it names and keeping
comments and the rest of the file (`card_tab/lints.rs`). Then it lists
what can be done with the card, with shortcuts: under "View", Rotate
clockwise (`⌥⌘→`), Rotate counterclockwise (`⌥⌘←`) and Show back side /
Show front side (`⌘⇧F`; Show front side only / Show back side / Show both
sides when both sides fit the preview, `card_tab/sides.rs`; grayed out, "No back side", on a card with one
side, and on a flip card, whose other half is read by rotating it);
under "Card", **Suggest text for missing fields** with their count (grayed
out, "No missing fields", when there are none; `docs/agent.md`), then
Suggest name, Suggest type line, Suggest rules text, Suggest flavor text,
Suggest rarity, Suggest mana cost and Suggest power/toughness (Suggest
loyalty on a planeswalker, Suggest defense on a battle), each a fresh
value for one field on the sidebar's face ("Back" on the right when it is
the back; `docs/agent.md`, "Suggest a fresh value for one field"); and agent
quick actions (Fix lint issues, Write flavor text, Suggest art prompt,
Make a variant), which send a prompt about the card to the agent panel,
and Balance check, which first finds similar real cards on Scryfall
(`docs/agent.md`, "Balance check"). A lint about a blank field (no art prompt, no rules text, no
P/T, loyalty or defense, a face with no name) has a "✦ Suggest" button
that does the same. Duplicate, Rename, Move to Archive and Export as PNG
(`export/images/<card>.png`) are in the file tree's context menu and the command
palette (`⌘⇧P`), the set overview in the Set menu (`⌘⇧O`); Show TOML,
hiding the sidebar is in the toolbar, the View menu and its keys; the
zoom in the View menu and the status bar. Under
them, "Art versions" shows every version of the card's art (the images
in `card art/` matching its name, `card::art_versions`) as a thumbnail; a
click shows it (only the `art` line changes), each tile's "print" box
puts it in `printed_art` or takes it out, and new files show as the watcher
sees them. Under the tiles, "Style ▾" sets the face's `art_style`; Provider
and Model set the app's Art settings (`card_tab/art_model.rs`).
"Generate art" draws a new version with that backend (`docs/art.md`),
shown as a pulsing tile until it arrives. The card's history is its tab's History view (and Set ▸
History…, `⌘Y`). The tab
emits a `CardCommand` and the workspace carries it out
(`workspace/card_commands.rs`).

### Updating Constructed formats

Run `python3 script/update-formats.py` when refreshing the
[format picker](magic-sets.md#add-format) for an app update. It reads
Scryfall's set list and Default Cards bulk file and the per-section dates
on Wizards' banned and restricted page. It writes just the set metadata,
status lists and card name membership masks in `crates/card/src/play/official/`.
Ship both files together: bit positions in `cards.tsv` follow the order of
`formats` in `catalog.json`. Check the diff against Wizards' set lists,
rotation and announcements, especially reprint sets and newly introduced
formats. The updater compares against the previous two files to leave
unchanged formats' dates alone. The set selection starts with main releases and covers missing
cards with additional products; the list of printings isn't exhaustive.
Run `cargo test -p card play::official` and
`cargo test -p app workspace::constructed::magic_tests` offline afterward.

### The file tree

Folders open and close with a click and stay as they were per set
(`expanded` in `<set>/.mtg/session.toml`, `workspace/session.rs`); a set
opened for the first time starts with all folders collapsed.

The rows are a GPUI `list` (`workspace/file_tree_row.rs` draws one), so
only those in view are laid out and drawn: with a 400-card `card/` open,
a frame took 18 ms when every row was drawn and takes 2.4 ms now (release
build, `bench:120` over the tree), as long as with the folder closed. The
status bar's card count is taken as the rows are read
(`Workspace::card_count`), not by reading the card folder every frame.
`workspace/tree_scroll_tests.rs` covers scrolling a long tree.

The tree follows the active tab (`Workspace::reveal_active_tab` in
`workspace/tree_nav.rs`): whenever a different tab is shown, however
(opened from the palette, Issues, Cards or a link, a tab or pane switch,
the session restored, a renamed file), the folders its row is in open
(kept as if opened by hand), the row becomes the keys' selection and
scrolls into view. It runs as the workspace draws, comparing the tab's
row with the one it showed last, so it costs nothing until the tab
changes. The set page, Cards overview, the other overviews and Issues have rows
of their own (virtual, below; the tree's search finds them by their
labels); tabs with no row (Settings, History, Keywords, Art
styles, the archive, …) leave the selection as it is. While the tree has
the keys it waits until they leave it, unless the tab is the row they're
on (the arrows, `Space`), so it never moves rows under them. A row the Search box
or the card filter hides gets its folders opened but isn't selected. A
folder closed by hand stays closed until another tab is shown.

The Search box at the top filters the whole tree: every file
in every folder (`card art/`, `card/`, `template/` and its subfolders,
`export/`, `set.toml`, …) by its name, card files also by the card's name,
type line and rules text (each face's, and every translation's in
`[lang.<code>]`), and images in `card art/` also by the names of the
card or face they belong to (the one they are named after,
`card::art_match`, or that has them as its `art`; its translated names
too), so "serra" shows `Serra Angel – 2.png` and a card's name, in either
language, shows its art versions. A TOML file with a `name` (a keyword, a
card type, an art style, a print run, `set.toml`) is found by it and by
its `[lang.<code>]` names, a Markdown file by its `# ` title: what Go to
File finds them by. Matching ignores case,
every word must match, and a word matches as typed or as a name key (only
ASCII letters and spaces), so "niv mizzet" finds `Niv-Mizzet, Parun.png`.
A word `art:`, `card:` or `template:` (alone or before a word:
`art:serra`) keeps the filter to `card art/`, card files or `template/`. The
folders of the files that match show open, the matched part of each name
is highlighted, the count of matching files sits in the box, and
`Esc` clears it. The shared card filter ([Card filters](#card-filters))
hides the card files it doesn't let through, searching or not. The matcher is `workspace/tree_filter.rs`, with its tests. The card folder's "+" makes a card from a
template with the next collector number, as `⌘N` does. A card row shows
Duplicate (⧉), Rename (✎) and Delete (🗑) on hover, and the same in its
right-click menu. Rename renames the file (to lowercase with underscores),
not the card; Delete closes the tab and moves the file to the archive
("The archive" below).
Every real row's right-click menu (cards, other files, `set.toml`,
folders; not the overviews' virtual rows) ends with Copy Path (the full
path) and Copy Relative Path (from the set's folder, with `/`;
`Workspace::copy_tree_path`).
Every other file but `set.toml` (art, part overrides, exports, …) shows
Delete on hover and in its right-click menu, and images in `card art/` and
`template/cards/` also Rename (the stem; the extension stays), as do
style files in `art styles/` (the name becomes a style id, lowercase with
dashes; the cards and `set.toml` follow, and a built-in's id is refused,
`workspace/art_styles.rs`), and Duplicate (a copy beside it,
`card::art_styles::duplicate`, as the Create New Art Style page's; copies are named "<Name> copy", then "<Name> copy 2", by `card::art_styles::copy_name`). Deleting
art or a part override fixes the cards that used it first
(`workspace/file_delete.rs`, `card::deleted`;
[card-format.md](card-format.md#deleting-a-version)).

Folders (`workspace/tree_moves.rs`): every folder's right-click menu has
New Folder… (and New Card in `card/` and its subfolders), a subfolder's
also Rename… and Move to Archive (its files as one entry); `card/` and
`lore/` have a "+" menu. Rows drag (`DraggedPath`); the row under the
pointer picks the drop folder (a folder row itself, a file row its
folder), highlighted with its rows, and a closed folder opens after
600 ms; `Esc` stops the drag (`cx.stop_active_drag`). What may go where,
and what to rewrite after, is `card::moves` (`destination`, `fixups`),
tested there; ids of cards are `card::card_ids`. Content folders are read
recursively through `card::folders::files_under`, and
`folders::content_ancestor` tells which folder a path is in at any depth
(also for relative paths, as the sync code has them).

The tree also works from the keyboard (`workspace/tree_nav.rs`, keys in
[shortcuts.md](shortcuts.md#file-tree)): its rows' element has the
`ProjectPanel` key context and a focus of its own (a click, or `⌃0`), and a
selected row (`tree_selected`, by path, an outline) that is not the active
tab (the highlighted row). `tree_nav::step` is the state machine (`↑`/`↓`
over the rows shown, search results included; `→`/`←` open, close or move
in and out, only move while searching), with its tests; the selected row is
scrolled into view. `⌘⌫` archives the selected row as its menu would
(`delete_card` or `delete_file`, no confirmation since the archive restores
it) and selects the next one. Archiving runs in the background ("The
archive" below).

A click on a row, or a file the arrows select, opens it with `open_path`
and gives the keys back to the tree (a double click leaves them with the
file, as Zed's). The tab the arrows opened is `tree_preview`, closed
when the next one opens unless it's pinned or unsaved, and kept once the
keys leave the tree (`watch_tree_focus`). While a row is renamed the key
context is `ProjectPanel editing` and the tree's keys are bound to
`ProjectPanel && !editing`, so the field gets Space. Renaming in place
is `workspace/tree_rename.rs`: `target` works out the new path for each
kind of row (card, keyword, art style, folder, other file) and why a
name can't be used (tested without a window), and the row's own rename
path then runs, so references follow. The field stops its mouse-downs
from reaching the row and the tree: the tree taking the keys would blur
the field (which renames or closes it) and the row would open the file.
The tree's mouse and key tests are `workspace/tree_nav_tests.rs`.

### The command palette

`⌘⇧P` opens the command palette, `⌘P` (and `⌘T`) Go to File…; both are
the picker in `palette/mod.rs` (a query, rows ranked by `palette/fuzzy.rs`,
which folds case and diacritics, only the visible rows drawn), opened over
the window by `workspace/palette.rs`. Go to File ranks with its own,
stricter match (`workspace/finder_rank.rs`, tested). Its rows
(`workspace/finder.rs`) come from the file tree's index
(`workspace/tree_filter.rs`, read again as files change), never from the
filter's rows, and opening it reads no file; the files opened in the
window (`Project::recent_files`) come first. Every command lives in one table,
`COMMANDS` in `crates/app/src/commands/mod.rs`:

```rust
command("Card: Duplicate", When::Card, || Box::new(DuplicateCard)),
command("File: Print…", When::Always, || Box::new(Print)).menu(File, 160).separated(),
```

**To add a command**, add that one line: its name as `"Context: Name"`
(Set, Card, Agent, View, Tab, Pane, GitHub, Edit, Window, Help, App), when it applies (`When::Always`,
`Card` for a card tab, `Overview`; `MenuOnly` keeps it out of
the palette) and the GPUI action it dispatches. The action must be
handled on the workspace's element (most are, in `workspace/render.rs` or
`workspace/palette.rs`).

When it shows and when it's enabled, by what's open
(`commands::MenuState`: the active tab and its card, the GitHub user, the
set's remote, conflicts, print runs, a sample copy), are rules on the
same line:

- `.shown_if(|s| …)` hides the item (and leaves it out of the palette)
  when an alternative shows instead or its subject isn't there: Sign In…
  / Sign Out (`s.signed_in()`), Share on GitHub… / Open on GitHub
  (`s.shared()`), Resolve Changes… (`s.conflicts`), Reset Sample Set…
  (`s.sample_copy`);
- `.enabled_if(|s| …)` grays it out (and leaves it out of the palette)
  when it belongs here but doesn't apply to what is open: Show Back Side
  (`s.card.has_back`), Suggest ▸ fields (`s.card.suggests(…)`, the
  sidebar's own rules through `CardFacts::of`), Open Print Run or
  Boosters (`s.has_runs`);
- a `When` that doesn't apply grays the item out too (View ▸ Toggle
  Preview / TOML off a card tab), and the Card menu as a whole shows only
  on a card tab (`MenuBar::context`), as Mac apps hide context menus.

A label can say `{user}` (the GitHub user: "Sign Out ({user})") or
`{side}` ("Show {side} Side"). The workspace sends its `MenuState` each
time the active window draws (`workspace/menu_state.rs`); `menus::update`
builds the menu bar again, 60 ms later, only if it changed. What needs
the disk (print runs, old folders, a sample copy) is read when the set
opens and when its files change, the remote when the sync status is.
A new rule needs its input in `MenuState`, filled in `menu_state.rs`.

For a menu item, chain where it goes: `.menu(MenuBar, order)` puts it in
that menu (App, File, Edit, View, Card, Set, Print, GitHub, Play, Window,
Help; a menu with no items isn't shown), items going in ascending `order` (numbers in tens leave
room between); `.separated()` puts a separator before it, and
`.label("…")` names the item when the name after the colon won't do
(`{app}` is the app's name: "Quit {app}"), `.submenu("…")` puts it in
a submenu of its menu (View ▸ Editor Layout, Card ▸ Suggest) and
`.os(OsAction::…)` marks Edit's items as macOS's own so text fields get
them. Keep File short: a set's own commands go in Set, print runs and
exports in Print, the active card's in Card, sharing in GitHub, Play
Mode's window in Play (titled "Play Mode"). `menus.rs` builds the menu bar
from the table (`menus::tree`); the one item that isn't a command, File ▸
Open Recent, goes in at File's order 35. A test dumps the generated menus
for a card tab and compares them with the expected tree (grayed-out items
in parentheses), so a moved item shows up there; others check the
rules (card or not, signed in or out, shared or not) and that every menu
command is in its menu once, in order.

Windows and Linux have no menu bar, so the window draws the same tree in
its title bar: `menu_bar.rs` lays it out as Windows apps do
(`menu_bar::layout`: the app menu's About goes last in Help, Settings…
and Exit last in File; keys as Ctrl+… through `keys::keystroke_off_mac`)
and `workspace/menu_bar.rs` draws it (titles that occlude the title bar's
drag area, gpui-component `PopupMenu` dropdowns built from the window's
`MenuState` when they open, Alt and Alt+letter, the ☰ fold when the
titles don't fit; the underlined Alt letter is `menu_bar::mnemonic`, a
title's first except Play Mode's M). macOS doesn't draw it
(`menu_bar::shown`) unless a `screenshot` build runs with
`MTG_SCREENSHOT_MENU_BAR=1`, to look at it from a Mac, but the
tests do: `menu_bar.rs` checks the mapping and the Ctrl labels against
the macOS dump, and `workspace/menu_bar_tests.rs` opens GitHub with a
click and checks its items, a hover to File and Escape, and opens Play
Mode with a click and with Alt+M.

Keys come from the keymap (`workspace::bind_keys`): the palette shows the
action's shortcut and the native menu its key equivalent, so a key
binding added there shows up in both by itself. A test checks the names
are unique and have a context.

Fuzzy matching (`palette/fuzzy.rs`, tested on its own) finds the query's
letters in order and keeps the best-scoring alignment of them: word
starts and runs of letters score up, gaps and long texts down. A row's
label is matched first and its matched letters are shown bold; its
detail (a card's type, a file's folder, the command's context) and extra
text (rules, path) match too, at half the score. Each row has a boost:
commands run lately float up (`commands::History`, the last 12 in
`commands.toml` beside `recent.toml`; `MTG_COMMAND_HISTORY_FILE`
overrides it), and in Go to, cards come before art, art before other
files.

### The set page, Cards and Issues

Three tabs show the set's cards, all reading one `set_cards::SetCards`
that the workspace keeps for the open set (`workspace/set_views.rs`),
made when one of them (or the tree's Issues count) first asks for it.
The cards the shared filter and the search box let through are worked
out once, when the cards or the filter change, in one
`shown_cards::ShownCards` beside it, which Cards lists, the set page
counts and the Creature and Mana cost overviews compare (the file
tree hides cards by its own index, `workspace/tree_filter.rs`):

- **The set page** (`set_overview/`, Set overview in the tree, `⌘⇧O`): the
  set's name, code and actions with their progress, a summary linking to
  Cards, Issues and `goals.toml` (`set_overview/summary.rs`), its numbers
  against the set's goals (`docs/set-format.md`): card count, rarities,
  colors, card types, the mana curve of non-land cards and creatures at
  common, each marked ▼ under, ✓ on or ▲ over. Under them: the
  **skeleton**, a color × rarity grid of counts against goals (empty
  slots outlined in red; a cell opens Cards with the filter set to its
  color, rarity and type, `set_views::cell_filter`), each color's
  **common curve**, the **archetypes** and the **keywords**. "✦ Fill
  skeleton gaps" asks the agent for up to five cards for the biggest gaps
  (`workspace/fill_gaps.rs`), of the skeleton's card type when one is
  picked (`card::type_skeleton`). "Edit set.toml" opens `set.toml`'s tab, whose
  Preview is the set's settings (`set_toml_view/`,
  `card_tab/set_preview.rs`): each field edit is the tab's text with
  `card::set_edit` applied (only that line, or that `[[archetypes]]`
  entry; unknown settings and comments stay), autosaved 500 ms after
  the last keystroke;
  Edit Goals `goals.toml` (`workspace/goals.rs`), whose Preview is the
  goal settings (`goals_view/`, `card_tab/goals_preview.rs`): each change
  is the tab's text with a `card::targets_edit::GoalEdit` applied, saved
  as any edit is.
- **Cards overview** (`cards_view/`, `⌘⇧C`; its tab's persisted path stays `.mtg/cards`): every card, small, in
  collector-number order, badged with its lint count in the worst lint's
  color, its flag and its back face; the heading's Flagged (n) and ✦
  Review flagged; the filter row; a card's right-click menu
  (`cards_view/card_menu.rs`, carried out by `workspace/overview_cards.rs`).
  The grid (`cards_view/grid.rs`) fits as many cards in a row as fit at
  85% of their size and shares the row's width out among them (up to
  130%), so at any width or zoom a row ends at the pane's edge instead of
  leaving most of a card's width empty.
- **Creature and Mana cost overviews** (`compare_view/`, `⌥⌘C` and
  `⌥⌘M`; tabs `.mtg/creatures` and `.mtg/mana-costs`): one `CompareView`
  per kind, drawing `card::compare` (the set's filtered cards beside the
  goal preset's `card::reference` cards at their real counts).
  `charts.rs` has the paired bars and share rows, `creatures.rs` and
  `mana.rs` the pages. The filter row is `filter_bar::render`
  on the shared `FilterState`. A click on a bar, cell, shape or mana
  value column (`card::compare::Selection`: `ManaValue` on the curve,
  `CreatureMv` on the Creature overview's table and P+T bars) goes
  through `CompareView::select`, which lists that selection's cards
  under its chart and toggles off on a second click; no chart click
  touches the filter. Chart columns have debug selectors
  `<chart id>-<column>` (`mana-curve-3`, `creature-sum-3`) and the
  table rows `creature-mv-<v>`, for tests that click them.
- **Issues** (`issues_view/`, `⌘⇧I`): every lint grouped by id
  (`issues_view::groups`: worst severity first, then the biggest groups),
  the errors / warnings / suggestions filter, when they were checked,
  Fix all (n) and a row's Fix for one-click fixes
  (`workspace/quick_fix.rs`: `card::lint::fix_all_of` on each card's text,
  one history commit, the lints read again), else ✦ Fix all of this kind
  (`Workspace::fix_lints`, the agent's changes applied as any answer's); above
  the lints, the flagged cards as a group of their own
  (`issues_view::flagged`, from `SetCards::flagged`, so it follows the
  files) with Clear Flag and ✦ Review flagged, toggled by
  the filter's "n flagged" and never counted as lints.

Set overview, Cards overview, the Creature and Mana cost overviews and
Issues are virtual rows of the file tree, right under `set.toml` in
lexical order (`Virtual::ALL`)
(`set_views::with_virtual_rows`, drawn by `workspace/virtual_rows.rs`;
Set overview drawn as `set.toml`'s row was when it opened the set page):
their paths, `.set-overview`, `.mtg/cards`, …, name no file, so nothing is written, synced, archived or
committed for them; `Workspace::new_file_item` opens them, so Open, Open
in New Tab, the tree's keys and the session (`session.toml` names them by
those paths) all work as for files, and their menus have only Open and
Open in New Tab. Issues' row shows the count of errors, else warnings.
Set News (`.mtg/news`) is the last of them ([History](#history)).

The set page's panels flow in columns (`set_overview/flow.rs`): the
column count comes from the pane's width over the zoom; each panel has
an estimated height (rows of text), and `flow::place` tries every way of
sharing the panels out over the columns, keeping their order in each, and
takes the one whose tallest column is least (the first found of equals,
so the placement never jumps between frames). Panels stretch to their
column's width and the last in each column to the tallest column's
bottom; the mana curve's bars grow with it. The skeleton, common curve
and archetypes take their own, wider columns (the skeleton beside the
archetypes when two fit, the common curve across under them).

The heading's progress (`set_overview/progress.rs`) draws state the
workspace owns, read through a weak handle the set page observes: Fill
skeleton gaps' `set_progress::FillGaps` (asking, ready, failed, canceled;
moved on by the agent panel's tracked request, `agent/panel/tracked.rs`,
with a one-second tick for the elapsed time) and the art batch
(`art::batch::Batch`, the same one the status bar and the batch panel
draw). So the strip shows however the action started and survives
closing and opening the tab.

`SetCards` follows the files as they change, incrementally: it keeps
every card parsed and linted, and the watcher's paths go to
`SetCards::files_changed`, which reads and lints only the card files
named, on a background thread; a change to `card/` itself, or to the art,
reads the whole set. Reads carry a generation, so a slow older read never
overwrites a newer one. The numbers (`card::design::Report`) and the
set-wide art lints are worked out again from the cache, which is cheap.
Collector numbers keep themselves in order (`workspace/numbering.rs` over
`card::numbering`; the rules and triggers are in
[set-format.md](set-format.md#collector-numbers)).

Cards' grid is a GPUI `list` (`cards_view/grid.rs`): item 0 the heading,
item 1 the filter row (`filter_bar.rs`), then a row of cards per item,
so the heading and the bar scroll away with the cards as one page. When cards change, `resize_rows` adds or takes
away rows at the end and measures every row again in place; it never
splices the rows already there, because GPUI's `splice` moves a scroll
position inside the spliced range to its start, which made the grid jump
back to its first row after any edit in another tab. When the cards per
row change (pane width, zoom), the first card in view stays at the top.
Only a changed filter scrolls, to the filter row.

## Architecture

```
crates/
├── card_render/ draws a card as one image from a card template (template/ over template-default/), no GPUI
├── print/  PDFs of print runs and boosters, no GPUI: lib.rs (a file's
│           plan: its copies in order with their art), layout.rs (where
│           cards, bleed, crop marks go, in mm), places.rs (what each place
│           shows, backs and all, shared with the tabs), bleed.rs (the printed
│           image), pdf.rs (pages, footer naming the boosters)
├── card/   the model, no GPUI: Card (TOML in and out, unknown fields kept),
│           mana symbols, the project folder, placeholder art, file stamps
│           and the watcher's debounce, print runs and boosters
│           (print_run/: the model, sheets, collation, sizing, edits,
│           checks, migration), the
│           set's history (history.rs), line diffs (diff.rs), the archive
│           of deleted files (archive.rs) and an archiving's fix-ups
│           (archive_fixups.rs), the card filter (filter.rs),
│           a card's faces (faces.rs) and edits to one face (face_edit.rs),
│           and the gen-placeholder-art binary
├── sync/   sharing on GitHub, no GPUI (docs/github.md): git.rs (git with
│           the token in the environment), setup.rs (history into .git,
│           cloning), clone.rs and progress.rs (a partial clone in
│           three steps with progress and cancel), engine.rs (sync by merge, merge-tree in memory,
│           finishing a merge), held.rs (files held back while a
│           conflict waits), unfinished.rs (a git merge or rebase left
│           half-done by hand), merge.rs (TOML 3-way field merge),
│           conflict.rs (what to ask, in words), ai.rs (the AI merge
│           request), github.rs (the API through curl), sample/ (the
│           downloadable sample set: zip, releases, download, cache;
│           docs/sample-set.md; the mtg-sample binary); tested with a
│           local bare repository as the remote
├── mse/    Magic Set Editor (.mse-set) import and export, no GPUI
│           (docs/mse.md): tree.rs (MSE's text format), package.rs (the
│           zip), mana.rs and tags.rs (costs and tagged text), fields.rs,
│           import.rs and write.rs (into a set folder), export.rs; tested
│           with real MSE files in tests/fixtures/
└── app/    the GPUI binary `mtg-ai-set-creator`
    ├── main.rs          startup, windows
    ├── menus.rs         the menu bar, built from COMMANDS; File ▸ Open Recent
    ├── menu_bar.rs      that menu bar laid out for Windows and Linux, which draw
    │                    it in the title bar (workspace/menu_bar.rs)
    ├── recent.rs        recent.toml, the sets opened lately (no GPUI, tested)
    ├── repo_sample.rs   a checkout's examples/sample-set opened (and listed) as
    │                    the app's copy of the Sample Set, never itself
    ├── set_switcher.rs  the set switcher (recent sets picker)
    ├── commands/        every command, for the command palette (COMMANDS)
    ├── dropdown.rs      dropdown items: every dropdown ticks its current choice
    ├── palette/         the fuzzy picker: command palette and go to (fuzzy.rs tested)
    ├── theme.rs         One Dark colors and fonts, after Zed (and forska)
    ├── zoom.rs          the window-wide zoom: levels, settings, the rem-scaling element (tested)
    ├── project.rs       the open project (set.toml) and the file tree's rows
    ├── workspace/       the shell: docks, tabs, status bar, file watcher,
    │   ├── mod.rs       state, opening files, agent actions
    │   ├── file_tree.rs the file tree: search, new/duplicate/rename/delete cards
    │   ├── file_tree_row.rs one row of the file tree, drawn only in view
    │   ├── tree_nav.rs  the file tree's keys, preview tabs and Auto Reveal
    │   ├── tree_rename.rs renaming a tree row in place (tested)
    │   ├── tree_filter.rs what the search matches, the cards the filter hides (tested)
    │   ├── filters.rs   the shared card filter: its state, the Filters tab, the funnel
    │   ├── session.rs   panes, tabs, widths, folders and the filter, in <set>/.mtg/session.toml
    │   ├── pane.rs      a pane's tabs: closes, pins, Chrome's tab widths (no window, tested)
    │   ├── pane_group.rs the split layout: split, remove, neighbors, resize (tested)
    │   ├── panes.rs     the workspace's panes: open, show, close, split, move tabs
    │   ├── pane_render.rs drawing panes: tab bars, the tab menu, dividers
    │   ├── resize.rs    the drag handle for docks, the card sidebar and dividers
    │   ├── switcher.rs  switching sets: the picker, Open Recent, windows
    │   ├── palette.rs   the command palette and the pickers over the window, card actions
    │   ├── finder.rs    Go to File… (⌘P): every file, past the filters (tested in finder_tests.rs)
    │   ├── finder_rank.rs its ranking: names, word starts, paths, text, scattered last
    │   ├── card_commands.rs what the card sidebar's commands do
    │   ├── art_jobs.rs  generating art in the background into art versions
    │   ├── art_batch.rs art for every card without art: confirm, queue, cancel, retry
    │   ├── art_batch_view.rs its confirmation, status-bar progress and panel
    │   ├── fill_gaps.rs "Fill skeleton gaps": the request, its progress, Stop
    │   ├── history.rs   the set's history: automatic commits, undo, restore
    │   ├── timeline.rs  the whole set's History tab (Set ▸ History…)
    │   ├── archive.rs   deleting to the archive, restoring, the Archive tab
    │   ├── archive_job.rs archiving and restoring in the background, one at a time
    │   ├── github.rs    GitHub commands, the dialog over the window, the Resolve tab
    │   ├── git.rs       a window as git goes and comes: the history starts late, pages say why it is missing
    │   ├── sync_run.rs  when a shared set syncs, taking in the outcome, the cloud
    │   ├── sync_notice.rs a waiting conflict's banner and words, an unfinished git merge's buttons
    │   ├── print_runs.rs New Print Run…, New Boosters…, Size runs, ⌘⇧R, files kept current
    │   ├── print_page.rs the Print page's tab: ⌥⇧⌘P, printing in the background, Cancel
    │   ├── watch.rs     the file watcher: batching events, taking them in
    │   └── render.rs    drawing it
    ├── card_tab/        a tab on a TOML file: preview/TOML views, autosave
    │   ├── mod.rs       its state, preview and toolbar
    │   ├── sidebar.rs   the commands sidebar and CardCommand
    │   ├── lints.rs     the sidebar's lints and their fix buttons
    │   ├── history_view.rs the History view: versions, diff, restore
    │   ├── run_state.rs the print run and booster tabs: state, Generate, Size runs, hand edits
    │   ├── run_read.rs  reading their state in the background: one at a time, the latest text wins (tested)
    │   ├── run_header.rs their header: the cog button and Generate beside the name, warnings
    │   ├── run_config.rs the configuration page as data: sections, instructions (tested)
    │   ├── run_config_view.rs drawing it: rows, footer (Generate, Back, Discard Changes)
    │   ├── run_menu.rs  the page's dropdowns as data, recipe edits (tested)
    │   ├── run_fields.rs the page's number fields
    │   ├── run_list.rs  the List: boosters' cards, the right-click menu
    │   ├── run_preview.rs the Preview: pages, booster labels, tints
    │   ├── run_drag.rs  dragging a card to move it in List and Preview: drop targets, bar, ghost, edge scrolling (tested)
    │   ├── sheet_zoom.rs the Preview's size: a page across the pane × the zoom
    │   ├── zoom.rs      the preview's size: what fits a pane × the zoom
    │   ├── fit.rs       fitting a narrow pane: card size, sidebar, toolbar
    │   ├── toolbar.rs   the views, flip and sidebar toggle
    │   ├── rotation.rs  the preview's quarter turns, per tab
    │   ├── overlay.rs   the layout overlay over the preview
    │   └── editor.rs    the TOML view
    ├── card_image/      cards on screen: card_render images, cached
    │   ├── mod.rs       the cache (GPUI side), view(), the placeholder
    │   └── store.rs     full renders in memory and on disk, downscaling
    ├── github/          GitHub (docs/github.md): account.rs (the token, who it is),
    │                    dialog/ (sign in, share, open, invite), resolve/ (the
    │                    Resolve changes page, merge_all.rs: Let AI Merge All),
    │                    ai_merge.rs (Let AI merge)
    ├── constructed_view/ what Constructed's tabs show beside decks: a collection's
    │                    cards (overview.rs) and decks (decks_overview.rs), its format.toml
    │                    (format_page.rs) and collection.toml (collection_page.rs);
    │                    the shell is workspace/constructed/
    ├── deck_view/       a constructed deck's preview: its three sections (area.rs),
    │                    checks, commands and preview (facts.rs), saving (saving.rs), its TOML (text.rs)
    ├── deck_sections/   the deck sections both deck builders draw (Limited's and a
    │                    constructed deck's): columns and their endless grid (grid.rs), drags, free
    │                    sections (free.rs), the land icons that add basics (lands.rs), several cards selected
    │                    (select.rs) and what a drag shows (ghost.rs)
    ├── archive_view.rs  the Archive tab: archived files, Restore, Delete for Good
    ├── ai_prompts/      every prompt sent to an AI (all(), tested) and the AI Prompts tab (view.rs)
    ├── setup/           getting started: the empty center's welcome (welcome.rs) and the
    │                    Connect an AI / Connect GitHub tab (ai_page.rs, github_page.rs)
    ├── history_timeline.rs the set's History tab: commits and their files
    ├── news_view.rs     the Set News tab: cards, lore, keywords, styles, runs, template per day
    ├── live_image.rs    images of project files, reloaded when the files change
    ├── set_overview/    the set overview tab: numbers vs targets (header.rs),
    │                    skeleton, curves, archetypes, lints (panels.rs), the
    │                    panels in flowing columns (flow.rs, tested), the
    │                    virtualized grid (grid.rs), the Goals page (goals_page.rs),
    │                    the running actions' strip and buttons (progress.rs)
    ├── set_toml_view/   set.toml's Preview: its settings edited in place (render.rs)
    ├── set_progress.rs  Fill skeleton gaps' progress, no window (tested)
    ├── print_page/      the Print page: what can print (sources.rs, tested), its
    │                    summary, setup and preview strip
    ├── filters/         the card filter every card view shares (FilterState) and
    │                    the Filters tab (view.rs)
    ├── icons.rs         the asset source: the components' Lucide icons and the funnel
    ├── render.rs        exported card images (card_render, no window)
    ├── art_cli.rs       the generate-art subcommand (one card, or --missing)
    ├── art/             generated art: the ArtBackend trait, choose_backend,
    │   │                the prompt, OpenAI, fal.ai, Codex, mflux, placeholder (docs/art.md)
    │   │                batch.rs: a batch's queue state, run_all (no GPUI, tested)
    ├── agent/
    │   ├── mod.rs       the AgentBackend trait, its request and actions, choose_backend
    │   ├── codex_cli.rs the OpenAI Codex CLI backend (the default)
    │   ├── claude_cli.rs the Claude Code CLI backend
    │   ├── session/     a CLI session per chat: resume, the section diff, seeding and compaction
    │   ├── prompt.rs    what an LLM backend tells the model
    │   ├── actions.rs   reading and checking the model's ```actions block
    │   ├── stub.rs      the heuristic stand-in backend
    │   └── panel.rs     the chat panel
    └── screenshot.rs    scripted offscreen screenshots (feature `screenshot`)
```

`card` ← `card_render` ← `app`: the model and the renderer never depend on GPUI, so it can be tested and
reused (a CLI, a server, an LLM tool) without a window.

### Card filters

The filter is `card::filter::CardFilter` (no GPUI, tested): colors by
[the card's](card-format.md#a-cards-colors) (`including`: any of the chosen colors; `exactly`: those
colors and no others), the multicolor, colorless (nonland) and land
toggles OR-ed with them; rarities; type words, matched against the type
line's words (a face's too) or the card's layout (`Card::card_layout`), so
`token`, `split` and `adventure` work (a layout named as a type,
`planeswalker`, `battle`, `saga` or `class`, or as a custom type of the
set, is only a frame: the type line decides those), and the Filters tab offers the words
some card has (`filter::type_words`); a mana value range; lints (the
worst lint, or any warning); art (`card::art_missing::needs_art`, as the
art batch decides); rules text (`RulesFilter`: vanilla, French vanilla or
any, by `card::rules_text::kind_of` with the set's keywords, in
`Facts::rules`); and text, every word in the name, type line or rules
text as typed or as a name key (`art_match::normalize`). Parts are AND-ed,
choices within a part OR-ed. Type, color and mana value are judged
together by `CardFilter::passing_parts`, by the `costs` setting
(`CostMode`; Card's mana cost only is the default): with
Each face and a type word, the counted faces (`compare::counted_faces`)
of that type, each by its own cost, and the card passes when one face
passes all three; else the card whole. The overviews count exactly the
passing parts (`compare::Sample::entries_of_card`, `entries_of_reference`
for the goal's face rows). `CardFilter::active_groups` names the parts
that filter, for the funnel's count and tooltip.

`CardFilter::sets` holds library set codes, for a deck collection's cards. A
`Card` doesn't say its set, so `matches` leaves them out and the overview
(`constructed_view/overview.rs`) asks `in_set` beside it. In Constructed there
is one `FilterState` per collection (`Workspace::collection_filters`), shared
by its overviews and its Filters tab (`collections/<folder>/.mtg/filters`).
`play::Format::set_choices` lists the sets to offer, read with the library;
`FilterState::set_sets` takes them, offers none when there is only one, and
lets go of a chosen set the format lost. A set's own editor offers none, so
`Criterion::shown` leaves `Criterion::Set` out there.

A collection may hold a hundred thousand printings (some 700 MB read), so
the app reads its cards once: one shared pool per collection
(`shared_pool/`, by library and folder), which its Cards, Creature and Mana
cost overviews, its Collection overview, each of its open decks, Paste Deck
List… and the agent take. A view that needs other sets too (a deck naming
a set outside the format) reads only those and joins them to it
(`Pool::with`, sharing both's sets); what the deck builder makes of a pool
(its catalog, Quick add's names, the basic lands) is made once per pool
for every open deck (`deck_view/indexes.rs`), and the agent reads again
from a view's or a shared pool (`agent/play/pools.rs`). The first read
publishes the pool so far every 500 ms, the sets in the format's order
(`Pool::reload_by_parts`), so the Cards overview fills in as it reads; the
views that check decks wait for the whole pool. One poller per pool looks
for changed cards every 3 s while a view of it shows, and a set an import
brings (the jobs' `Added`) or a library read that moved the format's sets
asks for a read too: at most one read runs, one more follows when anything
asked meanwhile, and a read reads only the sets that changed or came
(`Pool::reload`), each pool a new `Arc` sharing the others (a read that
found nothing keeps the one it had). A big set's cards are freed on a
thread of their own (`card::play::pool::away`), so letting go of a pool
costs the UI thread little.

Its cards are filtered off the UI thread
(`constructed_view/collection_filter.rs`). When a pool arrives,
`card::filter_index::FilterIndex` makes a row per card, in the overview's
order, with what the filter asks of it (`filter::Prepared`), then works
out the search text (as name keys, translations included, and of the
lowercased text only what a word without a key can be found in:
`filter::SearchText`; one copy for the printings that read the same) and
the type words (`filter::TypeWords`), a set at a time: the index of a pool
read again takes over the rows, texts and type words of every set it
shares with the one before (`FilterIndex::renew`), so a reload of one set
makes that set's alone. Each change of the filter, the search or the AI's
result is one background scan of it, with a generation counter so a stale
scan stops; a notice that changes none of them (More filters, the counts)
scans nothing. While the overview's search box is typed in, a scan waits
for a 120 ms pause (the first key after a pause goes at once), and a search
typed on scans only what the last one found (`CardFilter::narrows`).
`Matcher::matches_prepared` judges by the prepared facts exactly as
`CardFilter::matches` does: `filter_index_tests.rs` checks both against a
copy of the old matching on made-up cards. The views share the result
(`collection_filter::Shown`, keys by row, never copied), each printing and
one per card, and with a type chosen also what the Mana cost overview's
type summary is out of (`CardFilter::untyped`), from the same scan; the overview's
selection looks a card's place up there, and the grid keeps the card first
in view where it is when cards above it come or go. On the shared fixture's
Legacy-sized pool (`card::fixtures::Spec::legacy`, 98,400 printings,
release) a 3-letter search scans in 12 ms, 10 ms typed on, where it took
1.4 s on the UI thread, twice per key (`time_filtering_a_big_pool`).

One `filters::FilterState` entity per set holds it, made by the workspace
(`workspace/filters.rs`), with the Search box's words (its text is never
kept) and what the workspace works out from the tree's index
(`tree_filter::Index`: the type words, and how many cards pass). The file
tree and Go to leave out `Index::hidden_cards` (lints, art and rules text are worked
out once a filter needs them); the overview observes the state and
filters by the parts and the search's words. Print runs, their tab and
the PDF never filter: printing draws from the whole set.

The filter is kept in `<set>/.mtg/session.toml` under `[filter]`
(`workspace::save_card_filter`), its defaults left out: `color_mode =
"including"` and `costs = "each_face"` are written, Exactly and Card's
mana cost only aren't, so a file without them opens with those. A file from before had the overview's
filter under `[overview]` with an archetype pair and text:
`Session::parse` takes it as the filter, without those (and ignores the
overview's old `sort` and `stats_filtered` there).

Cards overview shows matches in collector-number order. Set overview's
Cards link opens the matching cards; its panels, issues and goals always
count the whole set. The grid lays out only the visible rows (see above).
On a generated 303-card set (debug build, scrolling
120 points a frame for 120 frames with `bench:120`) a frame took 40 ms on
average (p95 93 ms) against 137 ms (p95 144 ms) when the whole grid was
laid out every frame.

The filter's parts, as the UIs show them, are listed once in
`filters::criteria::Criterion`: title, help, whether it filters, its
reset, a hover summary and, for the plain ones, its choices. The Filters
tab draws a section per criterion; the compact filter bar (below) a
control or row per criterion. Add a criterion there and both show it (the
matches on it are exhaustive, and `filter_bar_tests` checks the bar has every
section of the Filters tab).

### Compact card filters

The four overviews, the project dock, art style previews and both batch
confirmations share `filter_bar.rs` and `filter_bar/row.rs`. On every
full page (the four overviews and art style previews) the heading, the
bar and its More filters scroll with the content as one page, nothing
pinned: the Set and Cards overviews as items of their `list`, the
Creature and Mana cost overviews and style previews inside their one
scrolling div (`filter_bar_tests::pages_with_the_bar_scroll_whole`). A
batch confirmation scrolls its title, bar and list together above its
fixed buttons. The dock
stacks labels above their choices and scrolls independently of the files.
The bar's first row includes L for Land, and Set ▾ in a deck collection
(`filter_bar/sets.rs`, the kit's multi-select `Combobox`). More filters shows the mana range
(two dropdowns, `filter_bar::mana_range`, the Filters tab's too;
`criteria::set_mana_min`/`set_mana_max` keep the range from emptying) and other
criteria; when closed it counts active hidden criteria and
lists them on hover. The full Filters tab retains the explanations; the bar's one is the
Exactly / Including pill's tooltip. That pill and the costs pill are lit
only away from their defaults, so a fresh bar has nothing lit.
`FilterState` shares the expanded state for the session. Older sessions
open the prototype's `.mtg/cards2` as `.mtg/cards`, once per pane.

Art confirmations filter their eligible faces, not the file search results.
Changing a filter doesn't rescan the files or alter a running job.

### Saving

The files are the truth; there is no save command. A card tab writes its
file 500 ms after the last edit (`card_tab::AUTOSAVE_DELAY`, as forska and
Zed do), when another tab is activated, when it closes and when the app
quits. Writes go through a temporary file and a rename
(`card::project::atomic_write`).

### Tabs and panes

The center is a tree of panes (`workspace/pane_group.rs`, as Zed's
`PaneGroup`): splitting along the parent's axis adds a sibling, across it
nests a new axis; closing a pane's last tab closes the pane (unless it is
the only one). Each pane (`workspace/pane.rs`) has its tabs, pinned ones
first. A split (`⌘K` and an arrow, `⌘\`, the split button at the tab
bar's end, the tab menu, View ▸ Editor Layout) opens the active tab again
in the new pane: a card file then has two tabs, each with its own editor
(and its own view, rotation, read-only state). An edit in one shows in the
other at once (`Workspace::mirror_card_text`, on `CardCommand::Edited`);
only the edited one writes, so a file isn't written twice, except that
both tabs write the same text if both are flushed (tab switch, close,
quit) before the first write lands. Opening a file shows its tab if any
pane has one (the active pane's first), rather than opening it again.
The overview's Open in New Tab (`Workspace::add_background_tab`) opens
one in the background, as a browser does: the active tab stays active and
focused. It goes after the tab it opened last, so several keep the order
they were opened in, until a tab is shown (switching tabs, opening one);
then the next goes right after the active tab again. When the active
pane shows the card already, the new tab goes in a split to its right,
and the active pane stays active.
Move Tab to Next Pane, or dragging a tab onto another pane's tab bar,
moves it; a tab dropped where its file is already open is closed there.

The set's views in a tab (the set page, Cards, Issues, the Creature and
Mana cost overviews) are cached GPUI views (`render_item` in
`workspace/pane_render.rs`): a frame that redraws the window for
something else (a key in the agent's composer, an answer streaming in,
the file tree) reuses their last layout and paint instead of laying out
the whole page again, which took half of such a frame in a 400-card set
(a composer key beside the Creature overview: 15.7 ms with its frame,
8.2 ms cached). The catch is GPUI's rule for a cached view: it is drawn
again only when it is notified, the window is refreshed
(`cx.refresh_windows()`), or its size or text style changes. So such a
view observes what it shows (its `SetCards`, `ShownCards`, filters), a
change to a global it reads (the AI backends' names behind
`crate::ai_gate`, the card names' language, the zoom) refreshes the
windows, and a page laid out from its list's width on the last frame
(Cards, the set page) draws itself again when the list gets another
width (`ui::redraw_at_new_width`). `workspace/view_cache_tests.rs` checks
that each view draws what a frame drawn anew would after each change it
shows, and that a key in the composer doesn't draw the overview again.
The set page observes the workspace for the running actions it shows
(Fill skeleton gaps, the art batch), but draws itself again only when
those changed (`set_overview::progress::Progress`), not for every
workspace notify (each key in a card tab is one).

The file tree is a cached view too (`workspace/file_tree_view.rs`): it
follows every workspace notify and the set's `Project`, but not keys in
the composer or an answer streaming in, which drew its visible rows
again (a row's `ContextMenu` layout included). 200 composer keys beside
the set page with `card/`'s 400 rows open: main-thread draw samples
796–1161 → 599–673, the tree's rows 97–168 → 0–1. What the workspace
changes while it draws (`reveal_active_tab`) asks for the tree once the
frame is done (`Workspace::redraw_tree`). `workspace/tree_cache_tests.rs`
checks each change the tree shows, and that composer keys draw no row.
The `type-draw:` screenshot step times keys with the frame a window on
screen draws after each.

Tab widths follow Chrome (`TabWidths`): every unpinned tab is 180 points,
or narrower to fit (down to 96, then the bar scrolls); a pinned tab is 64
(its first letters and a pin). Closing a tab with its × or a middle click
keeps the width while the mouse stays over the bar, so the next tab's ×
comes under it; the tabs fit again once the mouse leaves. A close from
the keyboard or the menu reflows at once.

The tab menu's closes are Zed's with `close_pinned: false`: Close Others,
Left, Right and All leave pinned tabs; Close closes a pinned tab
too. Make Tab Read-Only makes a card tab's TOML editor take no edits
(selecting and copying work; the preview, the sidebar's commands and the
agent still change the file), shown by a lock in the tab.

`session.toml` keeps each pane's tabs (`[[panes]]`: `tabs`, `active`,
`pinned` (how many), `read_only`), the split (`[layout]`: `axis` "row" or
"column", `flexes`, `members`, a leaf naming its pane by index) and the
widths (`[widths]`: `left`, `right`, `card_sidebar`, in points), and
the card type the set page's skeleton shows (`skeleton_type`, a
`[targets.types]` key such as `"creature"`; left out for all types) and
Draw All Art in a Style's "Use the new art right away" (`use_new_art =
true`; left out when off, [art-styles.md](art-styles.md#draw-all-art-in-a-style)). A
file from before panes (`tabs` and `active` at the top) opens as one
pane.

The borders that drag (`workspace/resize.rs`) are one handle: a few
points either side of the border, a resize cursor and a highlight on
hover; a double-click resets it (docks 240 / 360, the sidebar 248, panes
equal). Docks and the sidebar keep between 160 and 600 points and leave
the center 240; panes keep 160 wide, 120 high. The widths are the set's
(in `session.toml`, as Zed keeps dock sizes per workspace); the card
sidebar's is shared by every card tab, kept at 100% and shown times the
zoom.

### Zoom

One zoom level (`crate::zoom`, a percentage in a GPUI global) scales
every tab's content in every window; `⌘+`, `⌘−`, `⌘0`, View ▸ Zoom In /
Zoom Out / Actual Size and the status bar's − 100% + step it through
the browser levels (50–300%). It is written to `settings.toml` as
`[ui] zoom` (left out at 100%) and read back when the file changes
(`settings::watch`), so the Settings tab's Zoom row and a hand edit zoom
every window too.

How: a pane draws its active tab inside `zoom::zoomed`, an element that
lays out, prepaints and paints its child with the window's rem size set
to 16 × zoom (`Window::with_rem_size`). Everything sized in rems scales
with no further work: GPUI's `text_sm`, `p_2`, `gap_3`, the theme's
`TEXT_UI_SIZE` and `BUFFER_FONT_SIZE` (the TOML and lore editors, the
History diffs), gpui-component's buttons and inputs. Text with no size
of its own is `1rem`. The docks, the tab bars, the title and status bars
are outside it and keep their size, as Zed's UI font size does while its
buffer font zooms.

So inside a tab, give sizes in rems: `zoom::pt(12.)` is 12 points at
100% (`rems(12 / 16)`). A size that has to be pixels (a card image's
width, which `card_image` draws at exactly that size so it stays sharp;
the overview grid's column math; the print preview's gaps) is the size
at 100% times `zoom::get(cx)` (`zoom::scaled`). The card preview is the
fit to its pane (up to 360 pt) times the zoom (`card_tab::zoom::shown`),
a print run's Preview a page across the pane times the zoom
(`sheet_zoom::card_width`), the overview lays out its grid in a pane
`zoom` times narrower and zooms the cards. Popup menus and tooltips are
drawn outside the tab and don't zoom.

### Watching files

The workspace watches the project folder recursively (`notify`;
`workspace/watch.rs`), so whatever changes a file — Finder, a shell,
`cp`, another editor (including those that write a temporary file and
rename it over the old one, as vim and VS Code do), `git checkout`, the
agent — shows at once. Reads and anything under `.git` are ignored. A
burst of events is taken in as one batch once it settles: 100 ms after
the last event, or 500 ms after the first at the most
(`card::watch::Debounce`). Events that came while the app took in the
last batch (a big answer's or a renumbering's hundreds of writes) are one
batch, counted from the end of the last, so the window draws between
the two (`watch::next_burst`). Then:

- the file tree is read again, so files and folders created, deleted or
  renamed anywhere (nested folders, `card art/`, `export/` too) appear and go;
  its search index (`tree_filter::Index`, which reads every card) is read
  in the background and taken in when it's ready;
- `set.toml` is reloaded, and with it the title bar and every preview;
- every card tab takes in its file's new text, unless the text is what
  the tab itself wrote or the tab has edits not yet written, which win;
- a card tab whose file was deleted keeps its text but says so (a banner,
  the tab in red, the status bar) and stops writing it, so autosave
  doesn't bring the file back; "Restore file" writes it again, and if the
  file comes back the tab follows it as before;
- the set overview reads the changed cards again, and the art versions in the
  card sidebar are listed again; a card's lore (linked pages, lints) is
  read again when a lore page changed, a lore page's referencing cards
  when a card did;
- images follow their files (`live_image.rs`). GPUI's `img(path)` keeps
  an image loaded from a path until the app quits, so a file written over
  in place would keep its old pixels. Every image of a project file is
  drawn with `live_image::file_img`, which remembers the file's
  modification time and length (`card::watch::FileStamp`); after each
  batch, an image whose file has a new stamp or is gone is dropped from
  GPUI's asset cache and the window's sprite atlas (freeing it) and read
  again. A deleted art file shows the "missing art" placeholder (an image
  tab says the file was deleted), and the art shows again when it comes
  back.

When checking this with offscreen screenshots, remember the offscreen
window draws only on `shot`, and a reloaded image loads asynchronously
from that draw: take two shots after changing an image file.

### History

Every set keeps a history of its own: a git repository at
`<set>/.mtg/history.git` (bare, used with `GIT_DIR` and `GIT_WORK_TREE`,
`card::history`), so the app never commits to a repository the set folder
sits in (`examples/sample-set` is inside this one; `.mtg/` is in
`.gitignore`). Commits run the git CLI with the user's and the system's
git config left out (no hooks, no signing) and record everything but
`.mtg/` (so not the archive: a deleted file's last version is already
in the history, and git stores a restored file's blob once) and
`export/`. `workspace/history.rs` commits:

- a snapshot when the set opens ("Snapshot on opening"), if anything
  changed since the last commit;
- after each agent reply that created or updated cards ("Agent: created
  card/ember_hound.toml, updated card/serra_angel.toml");
- when generated art arrives ("Generate art for card/x.toml:
  card art/x-3.png");
- after each burst of other changes the watcher saw (typing, generated
  art, files changed outside the app), coalesced into one commit
  (`card::history::commit_due`): 5 seconds after the last change, but no
  more than 60 seconds after the first while changes keep coming, so
  each pause in typing leaves a version to go back to: "Edit
  card/x.toml", "Edit card/x.toml, card/y.toml" or "Edit 5 files";
- for each deletion ("Archive card art/x-3.png, update card/x.toml"), restore
  from the archive ("Restore card/x.toml from the archive") and restored
  version;
- when the app quits or another set is opened.

An agent reply that changed cards has an "↶ Undo this reply" chip: it
writes the updated cards' text from before the reply back and moves the
cards it created to the archive ("Undo Agent: …"). The agent reads the
history too: its recent changes with the request each came from, who
wrote each field of a card, and the agent's changes the user undid or
rewrote soon after, which it records in `.mtg/agent/memory.json`
([agent.md](agent.md#memory)). Agent replies are
committed with the author "Agent", so History shows "agent" or "you".
A reply whose commit fails (another git holds the index for longer than
three seconds) is recorded as the agent's by the next commit, with
whatever else changed meanwhile (`Workspace::history_agent`).

Every text tab (`card_tab/history_view.rs`: cards, `set.toml`,
print runs, template TOML, `.md`/`.txt`) has a History view beside
Preview and TOML: the file's versions, newest first (50 at a time, "Show
50 more…"), each with its message, time, author and commit; the selected
one's line diff against the text now (`card::diff`, `similar`'s Myers
diff, three lines of context, the rest folded: red "−" lines are the
version's, green "+" the text now's); and "Restore this version", which
writes it through the tab ("Restore card/x.toml from <id>"). Set ▸
History… (`⌘Y`, `history_timeline.rs`) lists the whole set's commits
(100 at a time) with the files each changed (`A`/`M`/`D`); a click on a
text file opens it on its History view at that version. Restoring and
undoing commit what changed first, so nothing they replace is lost: if a
file they would write over still differs from the last version after
that (the commit failed after three seconds of waiting for another git's
lock, a merge or rebase is in progress in a shared set's repository, or
a sync conflict holds the file back: `History::unrecorded`), they change
nothing and the status bar says why. They are commits themselves, so
they can be undone the same way. To look by
hand: `GIT_DIR=<set>/.mtg/history.git git log --stat`.

Drafts and games are pinned to a commit of this history (`card::frozen`,
[play-mode.md](play-mode.md#what-a-draft-is-frozen-to)): when one is
dealt, the files its cards are drawn from are committed first if they
changed (`card::frozen::pin_within`, at most five seconds), and the
commit's id is kept in its file. Once one of those files changes, the
files its cards need are written as they were to
`<set>/.mtg/snapshots/<commit>/` and the cards are drawn from there
(`card::frozen::Frozen`; the views' `draft_view/frozen.rs` and
`game_view/frozen.rs`, which pin, read and refresh it on the background
executor, never the UI thread). A snapshot is a cache, pruned whenever
another is written. Its partial-clone path is tested against a local
bare repository standing in for GitHub (`card/src/frozen/tests_partial.rs`). A content
folder inside one (its `keywords/`, `card/`) is the snapshot's own:
`card::folders::content_ancestor` looks for `.mtg/` only up to the nearest
`set.toml`.

The open tabs' versions are listed again (`Workspace::sync_history`)
whenever a tab opens and after every commit, sync, restore and archive.
A file's list and count are two git runs, so they are kept
(`card::history::FileLogs`, `History::file_versions`) and read again
only when the history may have changed them: a new tab reads its own
file; commits on top of the last read (one parent each) read the files
they touched; a merge, a history moved back or rewritten, or a new
`user.email` reads them all. With 8 card tabs open, opening them took 80
git runs and a commit 17 (about 1.5 s until the tabs showed it, under
load); now 32 and 5 (0.2 s). `history_tabs_tests` counts the reads.

Work under a deadline (`card::history::until`) ends a git still running
at it (`card/src/history_run.rs`). One that only reads is killed with its
process group: the history runs git with `GIT_OPTIONAL_LOCKS=0`, so a
read takes no `index.lock` (a `git diff` that compares with the files is
no read: it refreshes the index under that lock whatever the setting, so
only `--cached` and diffs between commits are). One that writes is
never killed, as a killed git leaves its lock file behind: ten seconds
past the deadline its group gets SIGTERM, on which git removes its lock,
and the work goes on without it (on Windows it is left to finish). The
app never deletes a lock file: once commits have failed twice on the
same one (`index.lock`, a branch's `.lock`; the same file, by when it
was written), while no git of the app's writes in that repository
(`history::run::AtWork`), the status bar names it and says it can be
deleted when no other git works on the set. Every git the app runs has
its messages in English (`LC_ALL=C`, `card::git::command`), as the app
reads them. A commit that waits for another git (in the background,
before Restore and Undo) takes the editor's history for one try at a
time (`history::retrying`), so a commit on the UI thread never waits
behind its tries. Old versions a pin needs from GitHub
download one fetch per repository at a time (`history::download_turn`)
into a folder of their own (`<git dir>/mtg-download-<pid>-<n>`, the
repository's objects as alternates), whose packs join the repository
when it succeeds and which is removed whatever happens; a download ends
at the work's deadline, when the view that asked for it closes
(`history::cancellable`), or after ten minutes.

Set News (`news_view.rs`, `workspace/news.rs`, `⌥⌘N`) reads the same log as
days: `card::news::load` runs one `git log --since --name-status -M`
(`-M100%`, exact renames only, in a partial clone, so no old version is
downloaded), and `card::news::days` groups it by local day (the offset
at each commit, from `chrono`; a day's commits in the same second in
git's order) into Added, Changed, Archived and Restored, one line per
file a day of the kinds `card::news::ItemKind::of` lists (cards, lore
pages, creature-type pages, keywords, art styles, print runs, boosters) and one for
all of `template/`: a file's last `A` or `D` that day picks its group
(`A` in a "Restore … from the archive" commit is Restored), edits alone
leave it Changed; one file gone and one new of a kind in a commit that
neither archives nor restores is a rename. The template's line sums up
its files' net change over the day. Authors are You (the app's name, or
the set's `user.email`), Agent, or `@login` from a GitHub noreply email.
`card::news::fill_fields` reads what changed from the file before the
day's first commit and after its last: a TOML file's top-level fields
(and tables one level down, `lang.sv`), a lore page's lines added and
removed (`card::diff`), for at most 100 lines, and never in a partial
clone. `card::news::fill_titles` names lore pages by their title and
keywords, art styles, runs and boosters by their `name`, from the file in the set,
else (gone since) from the history, so no second history walk. The workspace loads it in the background whenever
it loads the History tab (after each commit, sync, restore and archive)
and when "Show 10 more days" widens the span by 10 days
(`card::news::DAYS`); `card::news::shown` collapses a day's group of more
than 10 lines to 5.

A set shared on GitHub keeps its history in a normal `<set>/.git`
instead (moved there when it is shared, marked `mtg.sync = true`;
`card::history::is_shared`), committed with the GitHub account's name;
the same commits go to GitHub when it syncs ([github.md](github.md#for-power-users)).

A set opened with GitHub ▸ Open from GitHub… is a partial clone
(`sync::clone`): `git clone --filter=blob:none --no-checkout`, then one
`git fetch origin <ids>` (`--stdin`) of the newest version's files,
which reports progress (a plain partial clone downloads them silently
at checkout), then `git checkout`. Its config has
`remote.origin.promisor = true` and `partialclonefilter = blob:none`,
which later fetches keep, so they bring commits and trees but no file
contents (`--no-tags` makes no difference). What that means here:

- `git log`, `--name-status` and `rev-list` need only commits and trees:
  the History tab's lists and counts never download anything.
- Reading an old version (`History::file_at`, `git show`) makes git
  fetch it from `origin` on the spot (a *lazy fetch*). The history's git
  commands in a partial clone (`card::history::is_partial`) carry the
  account's token for that (`card::history::set_fetch_env`, set in
  `main.rs` to `sync::git::Auth::env`; `sync::git::Repo::command` does
  the same) and give up on a stalled connection after a minute. A fetch
  that fails is `card::history::NOT_DOWNLOADED`, not "the file wasn't
  there". The History tab reads it in the background on a copy of the
  `History`, without holding its lock.
- Many versions at once go through `History::prefetch`: the versions'
  blob ids from `git log --raw` (trees only), those not here
  (`cat-file --batch-check` with `GIT_NO_LAZY_FETCH=1`), then one
  `git fetch origin <ids>`. The agent's card history (13 versions of up
  to 3 cards) and the flag-note migration use it.
- The flag-note migration looked for the commit that added a note with
  `git log -S`, which reads every version of the file (each one a
  separate lazy fetch). It now reads the file's last 50 versions,
  fetched in one go, newest first (`History::introduced`).
- `git merge-tree`, the fast-forward checkout and Force Sync's counting
  (`force.rs`, which reads both sides' files since the merge base)
  fetch the few old versions they need; merge-ort and checkout batch
  theirs.

Tested in `crates/sync/src/partial_clone_tests.rs` against a bare
repository with `uploadpack.allowFilter`, cloned through a `file://`
address (a plain path clones locally, copying everything, which the
other sync tests rely on).

#### Each collection's repository

In Constructed the library's own history keeps `sets.toml` and `games/`,
and each collection has a repository of its own (`card::play::repos`), kept as
a set's is: `<collection>/.mtg/history.git` until it is shared, then
`<collection>/.git`. Not a `.git` from the start, for a set's reasons: the
app's own repository stays the app's (its settings are put back when
anything else is in them), a `.git` means "shared" or someone's own, and
`History::open` tells the two apart already, so every part made for a set
(versions, Restore, `crates/sync`) works on a collection's folder as it is.

- `Library` names files relative to the library; `play::place` says which
  repository one is in, and `Library::commit_collection` is the one place a
  collection's files are committed: everything that changed in its folder, as
  in a set's.
- `play::transfer` moves and copies decks and folders between collections
  (and copies within one). What moves is written and committed where it goes
  before it is taken away where it was, so cut short it is in both, never in
  neither: `tests/transfer.rs` stops it at every step (`STOP`). The sidebar's
  side of it, with the question before a shared collection loses a deck, is
  `workspace/constructed/transfer.rs`. An undo is another transfer, back to
  the place and name from before, without bringing versions: the
  collection it returns to has them, and those made meanwhile stay in the
  other's.
- A deck's History follows it through renames and moves
  (`history/followed.rs`). Into another collection, its past goes along
  (`play::moved`): its versions as a line of commits of their own, joined to
  the target's by a merge that holds the deck at `decks/.moved/`, from where
  the move renames it into place; one `git fast-import` and one update of
  the branch, nothing rewritten. Not into a shared collection, whose History of
  the deck starts with the move.
- `Library::collection_history` gives a collection's `History`, one for the process
  behind a lock, which commits and syncs take turns by. In the window,
  `workspace/histories.rs` finds a file's (History, Restore, Undo).
- `play::Busy` marks a folder a sync works in: it isn't renamed, put aside
  or deleted under it. A rename changes the name at once, and the folder
  after the sync (`Library::follow_name`).
- A deleted collection's folder goes, whole, to the library's
  `.mtg/deleted-collections/`; a deck of it restored from the archive brings it
  back with its versions. A shared one is never committed to as it is
  deleted, so that nothing is deleted for the others.
- `play::carry` moves a library from before this over, once, as it is
  opened: it reads the library's `git log --raw -M`, follows each collection
  through its folder's renames and each deck through its moves, and writes
  each collection's commits (`git fast-import`, their messages, authors, times
  and trailers as they were) into a new repository beside its place, packed
  with every object it needs, checked against the library's last version
  and renamed into place. Then the library's history lets go of the collections
  in one commit. Its tests run on a library the app before made
  (`tests/fixtures/play-library-before-format-repos.bundle`), cut short,
  busy and with an older app writing to it meanwhile.
- `play::layout` moves a library from when a collection was called a format
  over, once, as it is opened: each folder of `formats/` to `collections/` by
  one rename, with what names files there (the archive, the session, the
  chats), then the name out of `format.toml` into a `collection.toml`, one
  commit in each repository. A repository opened from GitHub gets the same.
  What it writes comes from the files alone, so two people who do it to one
  shared repository write the same; where one has renamed the collection by
  then, the merge takes the old name in `format.toml` for the base
  (`engine.rs`, `old_collection_file`). The three moves run in the order
  `layout` (files), `migrate`, `carry`, `layout` (names), and only the
  repositories wait when git is missing.
- What a collection is and what its format is are two types,
  `play::Collection` (`collection.toml`) and `play::Format` (`format.toml`):
  the name, the folder, the decks and the repository are the collection's,
  the sets the format's.
- `play::share` is what sharing adds: the sets' names in `format.toml`,
  which sets here they are (`.mtg/known-sets.toml`), and taking a download
  in.

Syncing works on roots (`workspace/sync_roots.rs`): a set's window has one,
Constructed one per collection, each with its own `SyncState`; every sync
function takes the root it is about.

### The archive

Every delete in the app (the tree's Delete, the sidebar's Move to
Archive, an art or part version's ×, undoing an agent reply that created
cards) moves the file into the set's archive instead of the macOS Trash
(`card::archive`, `workspace/archive.rs`):

```
<set>/.mtg/archive/<UTC time>-<n>/entry.toml
<set>/.mtg/archive/<UTC time>-<n>/files/<the file's path in the set>
```

`entry.toml` holds `original` (the path), `deleted_at` (Unix seconds),
`kind` (`card`, `art`, `part`, `template`, `export` or `other`), `card`
(the card's name, for a card or its art) and a `[[fixup]]` per file the
deletion changed (`file`, `before`, `after`: the cards whose `art`,
`printed_art` or `[parts]` named a deleted version, the print runs and
booster files for a card), and `with`, the other files archived in the
same entry: a card archived from the tree, the sidebar or the overview
takes its art versions and part overrides along (`card::card_bundle`,
leaving any another card also uses), after a confirmation listing them;
Restore puts each back (at the next free `name-N` if taken). It is hidden under `.mtg/` (already ignored by git for the sample
set, and by the tree, the filter, the watcher, art matching, exports and
the history) rather than a visible `archive/` folder, so archived art
never matches a card or gets exported.

Set ▸ Archive…, or "🗄 Archive" at the foot of the file tree (with the
count), opens the Archive tab (`archive_view.rs`): the entries newest
first with a thumbnail (the image, or the card drawn), name, kind,
original path and age. **Restore** moves the file back; if a file has
taken its path since, it comes back as the next free `name-N` (the
version rule of `art_match`, any dash: `serra_angel-2.png` taken returns
as `serra_angel-4.png` if 3 exists). Its fix-ups are undone: a file still
exactly as the deletion left it gets its `before` text; otherwise field
by field where still valid (`art` back if the card still shows what the
deletion set, the number back in `printed_art`, a `[parts]` entry back if
unchanged), with the new path and number when it was renamed. A card's
copies in print runs come back the same way (not when it comes back
renamed). Cards also have **Restore and Open**. **Delete for Good** moves
one entry to the macOS Trash and **Empty Archive…** all of them, after
asking. Archiving and restoring are history commits.

Archiving (a card, a file or a folder), restoring, Delete for Good and
Empty Archive run in the background, so the window doesn't wait on git
or on reading every card (`workspace/archive_job.rs`,
`Workspace::run_archive_job`). The window writes the tabs, takes the
open tabs' texts, closes the tabs of what goes and says "Moving x to the
archive…"; one background task then commits what changed (the snapshot),
works out the fix-ups from those texts or the files
(`card::archive_fixups`), moves the files, writes the fix-ups and makes
the "Archive …" or "Restore …" commit: the order and messages the
history always had, so Restore and the Timeline undo as before. Back in
the window: the notice, the template cache when a part went, the art
versions, the archive's count and tab (read in the background too) and
the tree (its search index in the background). An open tab on a fixed
file takes the new text; one edited while the job ran keeps the edit
with the fix-up on top (`Change::redo`: print runs have the card taken
out again, a card's `art`/`[parts]` lines are carried over by a line
merge, a restore's fix-ups are undone on the edited text), else the edit
wins. One job runs at a time; another (a second Move to Archive, a
Restore) waits for it, and quitting or opening another set waits for a
running job's background work. Agent replies and their undo still
archive on the main thread, with their one commit for the reply.

### Card images

Every card on screen is one image drawn by `crates/card_render`, as
Cockatrice shows scans (`docs/card-rendering.md`); `card_image::view`
puts it in a view at a given width. It is cached on three levels:

1. the full render, keyed by `card_render::cache_key` (a hash of the
   card's data (its serde fields, tagged, not written out as TOML),
   `set.toml`'s fields, the art file's size and modification
   time, the set's card template (every file in `template/`, by size and
   modification time, and the built-in default, whose files `build.rs`
   hashes when the binary is built: at run time that took 40–90 ms on
   the main thread when a set opened with a card tab; the perf guard's
   `time_the_first_cache_key` checks it) and the renderer's
   version): 744 × 1039, or
   1488 × 2078 once the card is shown more than 1.1 × as wide in device
   pixels (zoom past about 110% on a Retina screen). Up to 384 MB stay in
   memory (least recently used dropped first) and every render is also
   written to `~/Library/Caches/mtg-ai-set-creator/cards/<key>.qoi`
   (lossless; read in about 1 ms at 1×, against 2.5–3.5 ms as the PNG it
   was until December 2026, and about a quarter smaller), kept to 1 GB
   (pruned at startup, where old `.png` renders go too, and each time
   another 64 MB was written), so a set opens with its images at once;
   a grid's card isn't written there but as a thumbnail (3.);
2. a copy per exact device-pixel width, scaled down with Lanczos3
   (`fast_image_resize`) and handed to GPUI as a `RenderImage`, so it is
   drawn 1:1 and sharp, clipped to corners of 0.05 × width (a grid's
   from its thumbnail, below). Up to 256 MB
   stay in memory (least recently used dropped first); a copy no view
   shows any more (a view not drawn for 5 s counts as showing nothing) is
   dropped from GPUI's sprite atlas but kept in memory, so showing it
   again (reopening a card) is instant;
3. a grid's copies on disk (`card_image/thumbs.rs`): every one at most
   512 px wide, at its ladder width (below), in
   `~/Library/Caches/mtg-ai-set-creator/thumbnails/<key>-<width>.thumb`
   (the colors as a JPEG at quality 90, the rounded corners' transparency
   as a PNG; about 90 KB for a Sample Set card, against about 1 MB for its
   full render), the least recently used dropped past 2 GB (some 24,000
   cards), so a big format's cards scrolled back to, or seen in a later
   run, come from disk in about 1.3 ms instead of being drawn again. A
   grid's full render isn't kept in memory, only its copy, so scrolling
   through a format doesn't push out the renders of the cards opened.

A grid's cards (the Cards overviews: `card_image::grid_view`,
`card_image::play::grid_view`; `card_image/cell.rs`) are cached for
tens of thousands of cards:

- a card is drawn, and its thumbnail kept, at the smallest width of a
  ladder about a tenth apart (`cell::LADDER`: …, 296, 324, 356, 392,
  432, … device pixels, and 744 and 1488, the full renders' own) at or
  above its width on screen. Its copy on screen is made at its exact
  width, from the full render when it was just drawn, else from that
  thumbnail (or one a step or two wider) scaled smoothly (Lanczos3):
  text keeps 96% of the exact copy's sharpness at 1× and all of it at 2×,
  where the GPU scaling the ladder copy down would keep 79% and 82%
  (`grid_bench_tests::a_ladder_copy_scaled_down_stays_sharp`). A window
  resized, a pane split or a zoom step draws a card again only when its
  width grows into another step, the disk holds a thumbnail per step
  rather than per width seen, and memory one copy of the card. A card's
  tab, the previews and the deck builders keep their exact widths;
- a card the user scrolls into view quickly (the grid's list scrolled by
  the user in the last 100 ms, `card_image::follow_scrolling`, and
  another card came into view in them too) is drawn only once it has been
  in view for 100 ms; any other at once: the grid just opened, its filter
  changed, a jump, a scroll a row at a time. While a
  grid flings past cards it shows what the caches have, a copy in
  memory or its thumbnail, read on the render queue, and an outline for
  the rest, at once; it draws nothing and writes no thumbnail for the
  cards it passes, and the rows ahead (below) and hovering (prefetch)
  ask for nothing to be drawn either. It draws the cards it stops at
  once they have been in view for 100 ms;
- the keys of cards lent as `&Card` (each holds a copy of its card) go
  once not drawn for 5 s, and those of shared cards once no one holds
  the card.

Each view has a *slot* (`preview:<file>:<side>`, `overview:<file>`).
Making a key stamps the card's art files and its set's art folder and
template (`card_image/keys.rs`), so the UI thread never makes one: each
slot keeps its last key and uses it at once while its card, set and
options are the same; a new slot's key, or one whose card changed, is
made off the UI thread with the other keys asked for in that frame, each
set's files and metadata looked at once (`card_render::cache_key_with`),
and the view shows what it showed meanwhile (a frame or so). Once the
watcher sees the set's files change (`live_image::refresh` calls
`card_image::files_changed`), or 500 ms pass, a slot's key is made again
in the background while the view goes on showing its image, and the view
is drawn again only if the key came out another (an art file written
over in place). Cards and sets passed as `&Arc` (the grids' shared
cards) are known again by their address, so a frame's lookups compare no
whole cards or sets; those lent as `&Card` are compared by value. Up to
16,384 slots' keys and 1,024 sets are kept, the least recently drawn
dropped first.
Drawing and scaling run on the render queue (`card_image/queue.rs`): a
worker thread per core but two, drawing several cards at once, one job
per slot at a time (zooming through sizes draws the last one). Workers
take what views on screen wait for first, the one asked for last first
(the card just opened, the tab just switched to, the rows just scrolled
to), then prefetches, then the background (a set's `warm` in file order,
a grid's rows ahead). A view keeps its job's place by being drawn: a job
for a card its view went on drawing without for 250 ms (scrolled off, a
fling past it) is dropped, and one whose view wasn't drawn at all for
500 ms (its tab closed or switched away) counts as background until it
asks again. The background never takes the last worker, so a card on
screen starts at once; a view's job for a card drops the background job
queued for it; at most four 2× renders run at once, for memory; opening
another set drops the last one's queued jobs. Each job sends what it made
to one task, which takes in everything that came at once and draws again
only the views that wait for those images (`cx.notify`), not every
window.
A job's result comes a frame after it is asked for at the earliest, so a
view with no copy at its size shows, in the same frame, the best thing
memory has (`card_image::State::stand_in`):

1. a larger copy of the same render, which the GPU scales down;
2. the full render, if memory has it, made into a copy at once (a
   BGRA copy, about 0.5 ms at 1×; at most 4 ms of this per frame, the
   rest wait), which the GPU scales down until the job's sharp copy comes;
3. a smaller copy of the same render;
4. what the slot showed before (an edit shows the old card until the new
   one is drawn).

With none of those the view shows nothing for 180 ms, then a neutral
outline of the card (the theme's element background and border; no
color or name, so nothing flashes), and when the card comes it fades in
over 100 ms (over the outline if it was showing). A card that fails to
draw (an error, or a panic in `card_render`, caught) never shows as a
blank: its views show the outline in the theme's error color with
"Couldn't draw this card" and the message, the message goes to stderr
(`card image <slot>: could not draw the card: …`), and it is tried again
after 30 s. To make waiting rare, the
images are made before they are asked for (`card_image/warm.rs`):

- when a set opens (and when `set.toml` or the template changes),
  `card_image::warm` queues its cards at background priority, up to
  1,000 at the card tab's size, drawn several at once: it draws
  each card the disk cache lacks and loads renders into memory while a
  quarter of the memory budget is still free;
- hovering a card in the file tree or the overview grid
  (`card_image::prefetch`) makes the card tab's copy, so it is there for
  the click;
- the overview grid lays out a screen's worth of rows around what is in
  view, so their images are asked for before they scroll in, and once it
  scrolls to another row `card_image::ahead` makes the three rows past
  those at background priority, in the way it scrolled (from their
  thumbnails, mostly; mid-fling only from those, and the rest once it
  stops); a collection's Cards overview does the same
  (`cards_view::grid::rows_ahead` says which rows, for both).

An edit, an
art file written over (the watcher redraws the views, and the art's
new stamp makes a new key), a new `set.toml` or a changed file in
`template/` changes the key, so the card is drawn again. For the
template, the watcher also calls `card_render::invalidate_template`, so
the change shows at once rather than at the template's next check (it is
looked at again at most every 500 ms; `docs/templates.md`). A change to
`card_render`'s drawing must bump `card_render::RENDERER_VERSION`, or the
disk cache keeps showing the old images (deleting
`~/Library/Caches/mtg-ai-set-creator/cards` clears it).

The render log (Settings ▸ Rendering, or `MTG_RENDER_LOG=1`) logs, with times, every edit and every image made:
where the full render came from (memory, disk, render) and how long it
and the scaling took, copies made from a full render in memory, how long
a view waited for its first image, and what `warm` did. In a release
build a card takes about 60–130 ms at 1× and 180 ms at 2× to draw, 5 ms
to read from the disk cache (now about 1 ms of it decoding) and 2–40 ms to scale, so a keystroke shows in
the preview about 230 ms later (the 150 ms pause, a frame, the render, a
frame). Opening a card the cache has in memory shows it in the tab's
first frame (the copy is made in about 0.5 ms); `warm` loads the sample
set's cards from the disk cache in about 0.2 s, or draws them all in
about 0.6 s on a set it hasn't seen (2.8 s when cards were drawn one at a
time). Before, opening a card always showed
the color-and-name placeholder for at least a frame (about 11 ms of
work from the disk cache, 60–130 ms for a card never drawn).

Drawing cards in parallel and the render queue (November 2026, a
10-core M-series Mac, release, cold caches; times from the render log
and `/usr/bin/time`, the app driven offscreen with the `frames:` and
`mark:` screenshot steps):

| | before | after |
|---|---|---|
| `render` of the sample set (40 images) | 2.8 s | 0.65 s |
| `render` of a 90-card set (MSE `monster-hunter`, 93 images) | 3.7 s | 0.71 s |
| `print` of the sample's default run, standard / high | 2.7 s / 6.0 s | 0.5 s / 1.7 s |
| `warm` of the 90-card set when it opens | 4.0 s | 0.6 s |
| a card opened while `warm` runs: preview shown after | 710 ms | 73 ms |
| a keyword's Preview (2 examples, 24 cards using it): all shown after | 900 ms | 160 ms |
| the same in a debug build: the examples / all shown after | 3.9 s / 10.3 s | 2.4 s / 2.8 s |
| a card opened while `warm` runs, debug build | 10.3 s | 1.7 s |
| `warm` of the 90-card set, debug build | 50 s | 11.6 s |

Every exported image and PDF was byte-for-byte the same as before.
Export Card Images, `render` and print (the CLI and the print page,
through `print::Job::renders`) read a card's render from the disk cache
under its key when it is there (`render::from_disk_cache`), the same
pixels: printing the sample's default run at standard quality with its
renders cached takes about 0.56 s of CPU instead of 1.3 s
(`render::tests::time_printing_from_the_disk_cache`, ignored; it checks
the PDFs are the same).
Before, `card_render` held one lock on its fonts for a whole card, so
renders ran one at a time whatever the thread count; a card a view
waited for queued behind the warm's and every other view's.

### The agent

The agent panel's backend implements `agent::AgentBackend`, answering with
text plus `AgentAction`s (`CreateCard`, `UpdateCard`, `Open`) that the
workspace applies, so a backend never touches the UI. `agent::choose_backend`
uses the locally installed Codex CLI when there is one, else the Claude
Code CLI, else the stub (the agent backend setting, [settings.md](settings.md),
or `MTG_AGENT=codex|claude|stub`, forces one). How it works,
the prompt and action protocol, and how to add a backend (such as the
Anthropic API): `docs/agent.md`. A prompt or model change is measured
with the eval suite, `agent-eval` (real CLI runs, never in `cargo test`):
[agent-evals.md](agent-evals.md).

The panel draws its chat as a GPUI `list` (`agent/panel/messages_list.rs`):
every message is measured once when the chat is shown (so the wheel
scrolls by real heights), then only those in view are laid out and
painted. With a chat of 144 messages, every redraw of the window took
19 ms when all of them were drawn and takes 12 ms, as with no chat, now;
scrolling the chat went from 19 to 4 ms a frame
(`scroll_tests::only_the_messages_in_view_are_drawn` guards it). Sending
a message reads the set's cards in the background, with the rest of the
request, and asks git for the requester's name only when its config
changed (`workspace::reviews::git_user_name`): Enter in the composer went
from about 40 to 10 ms on the 400-card set.

In that background read, the memory and the earlier versions come from
the set's history in a few git runs, however many cards a request shows:
`History::file_logs` reads many files' logs in one `git log` (the app's
own history, which has no merges; a shared set's take one each, at the
same time) and `History::files_at` many versions in one
`git cat-file --batch`. Spawning git takes 15–50 ms, so the old one run
per card and version cost 0.75–1 s a message on a 400-card set with 60
commits (2–2.5 s for the first), now 0.15–0.25 s
(`history_reads_tests::a_message_reads_the_history_in_a_few_git_runs`
counts the runs: 144 before, at most 5 now). The recent and rejected
changes share one `card::news::load` (the rejected changes' 14 days; the
recent changes take its newest commits back to the first one committed
before their 7 days, where `git log --since` stops), and an open card's
earlier versions are kept by their log's commits, so a later message
reads only the logs again. A message's request context is built once
(`prompt::Parts`): the prompt, the context inspector's plan (fitted
with the thread) and a session's record (fitted with the message alone)
all come from it (`session::tests`' check counts the builds); a build
takes about 19 ms on 400 cards, about 28 ms before its print section
used the request's cards instead of reading every card file again, and
was made two or three times a message. `agent/perf_tests.rs` times each step on the big eval
fixture and a 400-card set, profiles prompt building and writes prompts
to compare two builds byte for byte (ignored; run alone in release, with
`GIT_COUNT_FILE` and a counting `git` on the `PATH` to count git runs).
`agent/play/perf_tests.rs` does the same for Constructed on a synthetic
library (200 sets of 300 cards, three in five of them reprints, each file
with ten translations): the format's cards for a message, the request's
parts, the lookup tools, the names an answer gives and the repair check.
The pool is read once and kept while it is as read (`agent/play/pools.rs`),
and what a request makes of it once for the pool (`agent/play/index.rs`):
there, a message's cards went from 15.5 s to 0.2 s (a `stat` of each file),
its parts from 1.1 s to 0.03 s, a tool call from 22 to 51 s to 0.2 to 0.4 s,
and the check of three decks an answer wrote from 66 s to 0.26 s. The tool
server's process reads its pool once, starting as it starts.

## Tests

```bash
cargo test                # all crates
cargo test -p card        # the model: round-trips, unknown fields, frames, mana
cargo test -p card_render # the card renderer, with its golden images
```

Tests make their folders in the system's temporary folder (`TMPDIR`),
which must be outside any git repository: sharing refuses a set inside
another repository, so `sync`'s tests fail with "This set is inside
another Git repository". Where `TMPDIR` is inside a checkout (an agent's
workspace), run `TMPDIR=/private/tmp cargo test`.

The app's tests (`#[gpui_kit::test]`) run on GPUI's test executor, whose
clock moves only when a test advances it (`cx.executor().advance_clock`).
A wait in the app that checks the time (a debounce, "once the set is
still") reads `cx.background_executor().now()`, the clock its timer runs
on, not `Instant::now()`: with the real time, a slow machine ends the
wait in the middle of a test (renumbering on opening did,
`workspace/numbering.rs`).

`card_render`'s `sample_set` test runs `card-render` over
`examples/sample-set` and fails unless every side of every card (split
and aftermath halves, meld and other backs included) is drawn and isn't
blank (see-through or one flat color).

`card_render`'s golden test draws every card in
`crates/card_render/tests/golden/card` and compares it with
`expected/<card>.png`; a failure writes `out/<card>.actual.png` and
`out/<card>.diff.png` (changed pixels in red) beside them. After a change
that is meant to alter the look, look at the renders and accept them:

```bash
UPDATE_GOLDEN=1 cargo test -p card_render --test golden
cargo run -p card_render --release --bin card-render -- examples/sample-set /tmp/renders --sheet /tmp/renders/sheet.png
```

UI checks are done by running the app. For a look without a screen (no
screen-recording permission needed), build with the `screenshot` feature
and script it:

```bash
cargo build -p app --features screenshot
MTG_SCREENSHOT_STEPS="wait:1000,open:card/shivan_dragon.toml,wait:300,shot:/tmp/a.png,wait:800,shot:/tmp/a.png,key:cmd-e,wait:300,shot:/tmp/b.png,quit" \
  ./target/debug/mtg-ai-set-creator
```

A screenshot run finds no AI CLI by itself (`find_bin::looks_around`), so
LLM bots, the agent and the game's judge are off in it unless
`MTG_SCREENSHOT_AI=1` is set (a CLI path set in Settings still counts);
never set it in automated runs, which would spend the account's credits.
`MTG_SCREENSHOT_MENU_BAR=1` draws the Windows and Linux menu bar in the
title bar on a Mac too, so its menus can be shot there (`key:alt-m` opens
Play Mode's).
Play Mode's library is the run's own too: without `MTG_PLAY_DIR`, a
screenshot run uses a new `mtg-ai-set-creator-play-<pid>` folder in the
temporary folder (`play_library::dir`), so it never registers its sets in
the user's library or writes games and decks there. So is the sets
folder: a screenshot run (and every unit test) gets
`mtg-ai-set-creator-sets-<pid>` in the temporary folder instead of
`~/Documents/MTG Sets` (`project::sets_dir`), so Play Mode and the agent
never offer the user's Sample Set copy, and New Set, Duplicate Set and the
Sample Set's download and reset never write there.

Steps: `wait:<ms>`, `open:<path in project>`, `key:<keystroke>`,
`open:.mtg/drafts-view,wait:500,simulator` to open Limited from the editor,
on its set, and target its window, `play:limited` and `play:constructed` to
open Play Mode in that mode as from no editor, `limited:add=SMP`, `limited:lobby=SMP`, `limited:event=SMP`,
`limited:pick-order=SMP`, `limited:analytics=SMP`, `limited:games=SMP`,
`limited:ask=which_card_should_I_take` (the agent), `limited:view=deck`… to move around in Limited without aiming clicks
(`crates/app/src/workspace/limited/script.rs`), `editor` to return
to the editor, `help` to open Help ▸ Keyboard Shortcuts from the window
targeted and `shortcuts` to target its page,
`limited:game=quick`, `limited:game=bot`, `limited:game=mid`,
`limited:game=key=d`… to set up and play the game or lobby in Limited's
active tab, `cgame:…` for Constructed's
(`crates/app/src/game_view/script.rs`; a game is dealt in the background,
so `wait:` a few seconds after `quick`, `bot` or `llm`
before the next step, which otherwise finds no table; take a shot
before `key:` steps so the table has been drawn; `ai` and `llm` give the
table a canned transport, so the LLM bot, `judge`, `coach` and `review`
answer without a provider, `llm-hold`/`llm-release` keep its
requests in flight and `llm-fail` fails the next; `close` closes
the open game and `show-closed` unfolds the lobby's Closed group),
`limited:step=booster`, `limited:step=picks=12`,
`limited:step=hover=stem:<card>`, `limited:step=place=main:0:0>main:5:0`,
`limited:step=sort=side:color`… to play a local draft in the active tab and
arrange its deck area the same way, `limited:step=format=sealed` to choose in
the lobby, and `limited:step=bots-demo` or
`limited:step=bots-demo=<engine:model>` for LLM bots on made-up models, to
look at the thinking and speed menus with no CLI
(`crates/app/src/draft_view/play/script.rs`),
`deck:c:collection=SMP/SEC`, `deck:c:deck=SMP + SEC/Burn`,
`deck:c:overview=SMP + SEC`, `deck:c:split=right`, then `deck:fill=60`,
`deck:sort=main:free`… to make collections and decks in Constructed and
arrange the deck in the active tab (`crates/app/src/workspace/constructed/script.rs`,
`crates/app/src/deck_view/script.rs`; a debug build draws each card in
seconds, so give a deck or an overview `frames:30000` before its `shot:`),
`key:cmd-comma` for `⌘,`,
`type:<text>` (`_` presses enter), `type-draw:<text>` (as `type:`, with
the frame a window on screen draws after each key, timed), `click:<XxY>`,
`double:<XxY>` (double-click), `move:`, `held:alt` (keys held for the
mouse steps after it, `held:` for none), `keyup:space` (lets go of a key that
`key:` pressed, which stays down), `shot:<png>`,
`size:<WxH>` (resize the window), `scroll:<dy>` (at the mouse; negative scrolls down), `drag-draw:<XxY>` (drag there from the
last position, after `down:`, and print the draw times), `bench:<n>` (scroll
120 points and draw, `n` times, and print the draw times), `frames:<ms>` (draw
a frame every 16 ms for that long without saving, and write the draw times
to the render log), `mark:<text>` (a line in the render log), `info`, `quit` (see
`crates/app/src/screenshot.rs`). `type:` writes how long each key took to
the render log too; to type in a card's TOML, click its TOML tab
(`click:335x80`) and take a shot before typing (`key:cmd-e` right after
`open:` doesn't reach the tab). Images load
asynchronously, so take a shot twice (as above) when art matters; card
images are drawn in the background and asked for when a shot draws, so
take a second shot a moment after a change to a card (the first shows the
card's last image, or nothing or its outline, unless memory has the card).
Clicks hit what was last drawn, and the offscreen window draws only on
`shot`, so take a shot between a click that changes the view and the next
click. Positions are in points of the 1440×900 window (the PNGs are 2×).
Set `MTG_SETTINGS_FILE` and `MTG_RECENT_FILE` to temp files so a run
leaves your settings and recent sets alone; a run with
`MTG_SCREENSHOT_STEPS` never reads or writes the Keychain either way
([settings.md](settings.md#tests-and-screenshots)).

### CI

No workflow runs on a push or a pull request: check formatting locally
with `cargo fmt --all --check` (the settings are in `rustfmt.toml`).
`.github/workflows/fmt.yml` runs the same check on Linux, only by hand
(`gh workflow run fmt.yml`).

The platform check, `.github/workflows/ci.yml`, runs only by hand, after
platform-specific changes. Linux (`ubuntu-latest`), Windows
(`windows-latest`) and macOS (`macos-latest`, Apple silicon) each run
`cargo build --workspace --all-targets --locked` and `cargo test
--workspace --locked`, so the golden images have to match on all of them
(`card_render` draws with embedded fonts and tiny-skia, without the
system's fonts). Clippy runs too but only warns. Linux gets GPUI's headers
from `script/install-linux-deps`. The Windows job then smoke-tests the app
(`script/smoke-windows`): in-app screenshots of a card, the set
overview, the in-window menu bar (File, GitHub, the ☰ fold) and Play
Mode (its Home and a game against the Non-LLM bot) from a
`screenshot` build, and the release zip's subcommands and
the app started as a person would; its screenshots, logs and zip are the
`windows-smoke` artifact ([production-builds.md](production-builds.md#how-windows-is-tested)).
The Linux job runs the same steps under Xvfb with Mesa's software Vulkan
(`script/smoke-linux gui`; the `linux-smoke` artifact), with grabs of the
display for screenshots, as GPUI can't render offscreen on Linux. `os=linux-packages` builds the Linux downloads (AppImage,
`.deb`, `.rpm`, `.tar.gz`, x86_64 and aarch64) and installs and runs them
in Debian, Ubuntu, Fedora, openSUSE and Arch containers, and the AppImage
through `appimage-run` in a `nixos/nix` one for NixOS (`linux.yml`,
which the release runs too; [install-linux.md](install-linux.md#how-linux-is-built-and-tested)).

To run it by hand (`os` is `all`, `linux`, `windows`, `macos` or
`linux-packages`; the default, `all`, is every one of them):

```bash
gh workflow run ci.yml -R fc-io/mtg-ai-set-creator              # everything
gh workflow run ci.yml -R fc-io/mtg-ai-set-creator -f os=windows
gh workflow run ci.yml -R fc-io/mtg-ai-set-creator -f os=linux-packages
gh run list -R fc-io/mtg-ai-set-creator --workflow ci.yml       # its runs
```

The repository is public, so GitHub's hosted runners cost nothing, macOS
and Windows included; the check still runs only by hand, to keep the
queue short.

or on GitHub: Actions, "Platform check", "Run workflow". It checks the
branch it runs on (`main` unless `--ref`/the branch menu says otherwise).
Version tags don't run it: the release workflow's Windows job runs the
tests itself before building, and its Linux and macOS jobs smoke-test what
they build ([production-builds.md](production-builds.md)).

Before pushing, run `cargo fmt` (and `cargo test`). Code for one platform
goes behind `#[cfg(target_os = "…")]` with a fallback for the others, as
in `app_icon.rs`, `workspace/file_tree.rs` (the Trash) and
`workspace/print_page.rs` (opening the PDF); the CLIs the backends run are
found by `find_bin.rs` (`.exe`/`.cmd` on Windows) and started with
`find_bin::command`, other tools with `card::platform::command` (no
console window on Windows), set folders resolved with
`card::platform::canonical` (no `\\?\` prefix, which git refuses; a test
finds a plain `canonicalize()`), and per-user folders come from the `dirs`
crate. The Play library resolves its own root (`Library::open`, `at`), so
its paths equal the editor's. `TMPDIR=/tmp cargo test`, a folder behind a
link on a Mac, finds paths compared in two spellings, as Windows' short
names (`RUNNER~1`) are. Shortcuts use `secondary-` (⌘ on macOS, Ctrl
elsewhere), not `cmd-`, which is the Windows key on Windows. The app is
used on macOS; Windows and Linux are smoke-tested in CI (above); run the
check (above) after platform-specific changes.

## Forked dependencies

`gpui-base`, the input layer of gpui-kit, comes from our fork
[fc-io/gpui-kit](https://github.com/fc-io/gpui-kit), branch
`card-set-creator`: upstream's `v0.7.3` plus one change, described in the
fork's `FORK.md`. Text boxes stop `⌘→`/`⌘←` (End/Home) where a line
wraps, as Zed does and as gpui-kit's code editor already did
([shortcuts.md](shortcuts.md#agent-prompt); `textarea_keys/` puts back
Zed's whole-line `⌘⌫`, `⌘⌦`, `⌃A` and `⌃E`). The fork is ours only: it
isn't offered upstream. The rest of gpui-kit, and GPUI itself, come from
crates.io as before.

The root `Cargo.toml` takes it in with `[patch.crates-io]`, pinned by
`rev` (a commit, tagged `card-set-creator-v0.7.3` in the fork so it stays
reachable), so builds are reproducible. Cargo fetches it from GitHub, which
CI and the release builds can do because the fork is public. Where
cargo's own git client fails on TLS (a proxy that inspects it), set
`CARGO_NET_GIT_FETCH_WITH_CLI=true` to fetch with `git`.

To move to a newer gpui-kit: rebase the fork's branch onto the new tag as
its `FORK.md` says, bump `gpui-kit` here, set the new `rev`, then
`cargo update -p gpui-base` and check there is one gpui-base (`grep -c
'^name = "gpui-base"' Cargo.lock` prints 1; a gpui-base whose version
doesn't match what gpui-kit asks for is silently not used). Run the tests
(`textarea_keys/tests.rs` covers the change), `script/third-party-licenses`
and the platform check. If upstream has made the change itself, drop the
patch and the fork.

## Exporting

Every subcommand and flag: [cli.md](cli.md).

```bash
mtg-ai-set-creator export-cockatrice <set-dir> [out.xml]   # Cockatrice card database
mtg-ai-set-creator init <dir> [--name N] [--code C]        # a new set with the card template
mtg-ai-set-creator render <set-dir>                        # card images, then the database
```

`export-cockatrice` writes `<set>/export/<CODE>.xml`, a Cockatrice custom
card database (`<cockatrice_carddatabase version="4">`; drop it into
Cockatrice's `customsets` folder). The fields follow `mse_to_cockatrice.py`:
the rules text with the flavor text after a blank line, costs without braces
(`3WW`), `cmc`, `colors`, the main type, `pt` and `loyalty`
(`card::cockatrice`). `render` draws every card with `card_render`, as the preview
does, at 744 × 1039 (about 300 dpi), to `<set>/export/images/<card>.png`
(`crates/app/src/render.rs`, on all cores, no window), then rewrites the
database with `picurl="file://…"` pointing at them. In the app, File → Export to
Cockatrice (`⌘⇧E`) and Export Card Images do the same. The database lists cards by collector number; Cockatrice
sorts them itself.

### Card IDs for Cockatrice

Cockatrice makes one card of all cards of a name and picks among their
printings by ID, so every `<set>` of the database has a `uuid`, and a deck's
`.cod` the same (`card::cockatrice_ids`). It is stored nowhere, but made of
the first commit of the set's history, the card's id (its file's name, as
decks name it) and which side it is. So it is the same in every export and
for everyone a set is shared with on GitHub, and stays when a card's name,
number, text, art or folder changes, or the set's name, code or language. A
copied card has another file and a duplicated set another history, so their
IDs are their own. Renaming a card's *file* changes its ID (export the set
again), as decks then no longer find it either.

A set without a history (a folder the app never opened, or no git) is
exported without IDs, as before. The cards of a [Magic set](magic-sets.md)
have Scryfall's ID (`scryfall_id`) in both: the one Cockatrice's Oracle gives
its own printings (MTGJSON's `scryfallId`), the same for both sides of a card.
Those without one, in a set not updated since the app kept them, have an ID of
the app's in the set's export and none in a `.cod`. An ID Cockatrice (3.0.2) doesn't know shows a picture by the order of
the person's sets, as no ID does, with two differences: it passes over a
printing the person pinned, and over pictures they put in `pics/<CODE>/`
by hand.

Magic Set Editor sets go both ways with `import-mse` and `export-mse` (File ▸
Import ▸ / Export ▸ Magic Set Editor Set): the `mse` crate, no GPUI, tested
with real `.mse-set` files and a golden export ([mse.md](mse.md)).

### Generating art

```bash
MTG_ART=codex mtg-ai-set-creator generate-art <set-dir> serra_angel.toml [n]
```

writes `n` (1 to 4) new versions of the card's art with the art backend
(`crates/app/src/art_cli.rs`; backends: `docs/art.md`).

### Printing

```bash
mtg-ai-set-creator boosters <set-dir> new "Draft night" --kind draft-booster  # a booster file
mtg-ai-set-creator boosters <set-dir> size draft-night 24                      # runs sized for 24, collated
mtg-ai-set-creator boosters <set-dir> check draft-night                        # totals and warnings
mtg-ai-set-creator print <set-dir> boosters/draft-night [--paper a4|letter] [--bleed mm] [--gap mm] \
  [--crop-marks | --no-crop-marks] [--backs] [--stale-ok] [--out file.pdf]
```

A print run (`print runs/<run>.toml`) and a booster file
(`boosters/<file>.toml`) are each a recipe and the print generated from
it (`card::print_run`, `docs/print-runs.md`): a run's copies from its
sheet (`print_run::runs`, striped by `print_run::sheets`), boosters
collated from the runs' copies (`print_run::collate`, slots in
`print_run::boosters`), runs sized for N boosters by `print_run::sizing`.
`print` (and Print…, `⌥⇧⌘P`, in the app) writes the generated print's
copies in order, 9 to an A4 or US Letter page at 63 × 88 mm
(`crates/print`), to `export/print/<code>-<file>-<paper>.pdf` (or one per
`split_every` boosters, `split.rs`). Each card and art is drawn once per
job at the run's quality (`render.rs`: 1488 × 2078 for `high`, 744 × 1039
for `standard`, 496 × 693 for `draft`), on every core, given its bleed
(edge pixels extended, rounded corners filled with the border color) and
embedded once per file as a JPEG (quality 92, 85 or 80, or
`jpeg_quality`) that every copy draws. `print::Job` carries the
progress callback and cancel flag the app's status bar uses. To look at a page
without opening Preview: `qlmanage -t -s 1800 -o /tmp out.pdf` (page 1 as
a PNG).

The print run and booster tabs are card tabs on those files
(`card_tab/run_*.rs`): their configuration page's (`run_config.rs`) number
fields (`run_fields.rs`) and dropdowns (`run_menu.rs`, a booster file's
slot → run mapping among them)
change the recipe through `print_run::edit` (keeping comments, so it
autosaves), Generate rewrites `[generated]`, and hand edits go through
`print_run::hand` and mark it edited. A booster tab reads its runs from
disk (`print_run::content`) for its warnings, so a run changed in its own
tab shows as "changed" here once it's saved. A tab reads its file against
every card and the art folder (`RunState::read`) in the background, one
read at a time (`run_read.rs`): edits and watcher batches while one runs
make one more read of the latest text, only the latest is shown, and an
edit by copy made before it's back reads the text on the spot. A pass over
the set's cards shares one `card::art_match::ArtFolders`, so `card art/`
is read once, not for every card and side (`set_cards_in`,
`print::plan_text_with`, the `*_in` functions in `art_versions`). Outside such
a pass, the index of `card art/` (`ArtIndex::cached`, asked for by every card
image's cache key) and of the template's part overrides are kept in a
`card::folders::StampedCache`: a hit `stat`s the folder and each of its
subfolders and lists nothing (2 µs with 1,000 images, where listing the
folder took 1.8 ms; guard `folders::stamped_tests::time_a_stamped_hit_in_a_big_art_folder`).
The workspace
(`workspace/print_runs.rs`) sizes runs (written, and taken in by open
tabs), renames and removes cards in every file when cards are renamed or
deleted in the app, and moves an old `print/` folder and `pickorder.toml`
to the new folders when a set opens (`print_run::layout_migrate`,
`print_run::migrate`).

## Placeholder art

```bash
cargo run -p card --bin gen-placeholder-art -- examples/sample-set          # missing art only
cargo run -p card --bin gen-placeholder-art -- examples/sample-set --force  # redraw all
```

It draws an abstract gradient in the card's frame colors for every card
without art (its `art` file, or an image in `card art/` matching its name,
written as `card::art_versions::version_base` names it), seeded by the
card's name. `--versions N`
draws versions 2 to N of each card's art too (`serra_angel-2.png`, …, in
other hues; see "Art versions" in `docs/card-format.md`), and card file
names limit it to those cards:

```bash
cargo run -p card --bin gen-placeholder-art -- examples/sample-set --versions 3 serra_angel lightning_bolt
``` The agent stub
does the same for the cards it creates.
