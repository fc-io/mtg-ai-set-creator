# Shortcuts

Every key binding in the app. The global keymap is
`workspace::bind_keys` (`crates/app/src/workspace/mod.rs`); the set
switcher, the agent's composer and the file tree's filter handle a few
keys of their own. Keep this page in step with them.

On Windows and Linux, `⌘` is Ctrl (the bindings say `secondary`), so
`⌘B` is Ctrl+B and `⌥⌘T` is Ctrl+Alt+T; `⌃R` and `⌃0` are macOS only
(the set switcher is Ctrl+Alt+O there). The app itself shows each
platform's keys (Ctrl+Shift+F on Windows and Linux; `crates/app/src/keys.rs`).

On Windows and Linux the menu bar is in the window's title bar
([features.md](features.md)), and the keyboard reaches it as in other
Windows apps:

| Keys | Action |
| --- | --- |
| Alt (alone) | Put the keyboard on the menu bar (again: leave it) |
| Alt+F, Alt+E, Alt+V, Alt+C, Alt+S, Alt+P, Alt+G, Alt+M, Alt+W, Alt+H | Open File, Edit, View, Card, Set, Print, GitHub, Play Mode (its M: Print has the P), Window or Help |
| ← / → | The previous or next menu (on the bar, or in an open menu) |
| ↓ / Enter | Open the menu the keyboard is on; in a menu, move or run the item |
| Esc | Close the menu |

## Window and tabs

| Keys | Action |
| --- | --- |
| `⌘B` | Toggle the project panel (left dock) |
| `⌃0` | Focus the project panel: the file tree takes the keys ([below](#file-tree)) |
| `⌘R` | Toggle the agent panel (right dock) |
| `⌘⇧A` | Show and focus the agent's input |
| `⌘W` | Close the tab |
| `⌘⇧T` | Reopen the tab closed last, where it was; again for the one before (File ▸ Reopen Closed Tab) |
| `⌘⇧]` / `⌘⇧[` | Next / previous tab |
| `⌃Tab` / `⌃⇧Tab` | Next / previous tab |
| `⌥⌘T` | Close the other tabs (not pinned ones) |
| `⌘K E` / `⌘K T` | Close the tabs left / right of this one |
| `⌘K U` | Close the clean tabs (nothing waiting to save, no error) |
| `⌘K W` | Close all tabs (not pinned ones) |
| `⌘K ⌘W` | Close all tabs, and the panes left empty |
| `⌘K ⇧↵` | Pin or unpin the tab |
| `⌘\` / `⌘K →` | Split right (the tab opens again in a new pane) |
| `⌘K ←` / `⌘K ↑` / `⌘K ↓` | Split left / up / down |
| `⌘K ⌘←` / `⌘K ⌘→` / `⌘K ⌘↑` / `⌘K ⌘↓` | Focus the pane to the left / right / above / below |
| `⌘⇧P` | Command palette: run any command ([below](#command-palette-and-go-to)) |
| `⌘P` (or `⌘T`) | Go to File…: any file of the set by name, path, title or card name, in any language, whatever the filters hide ([below](#command-palette-and-go-to)) |
| `⌘+` (`⌘=`) | Zoom in: every tab, in every window ([below](#zoom)) |
| `⌘−` | Zoom out |
| `⌘0` | Actual size: back to 100% |
| `⌘M` | Minimize the window (Window ▸ Minimize) |
| `⌘Q` | Quit (writes unsaved edits first) |

The status bar's "☰ Project" and "✦ Agent" toggle the docks too. The
keys are Zed's; `⌘K` chords are two keystrokes (press `⌘K`, let go, then
the next key). Make Tab Read-Only, Close Pane and Move Tab to Next Pane
have no keys (the tab's menu, View ▸ Editor Layout and the command
palette have them). A middle click closes a tab; a pinned tab stays.

The menu bar shows each command's keys too: File (new, duplicate and open
sets, tabs), Edit (Undo, Redo, Cut, Copy, Paste and Select All, for the
text fields), View, Card (the active card: duplicate, rename, archive,
export, flag for review, flip and rotate, art, Suggest ▸, Balance Check), Set (New Card, overview, art for every
card, Create New Art Style… and Draw All Art in a Style…, template,
history, archive), Print (print runs, boosters and
exports; printing itself is File ▸ Print…), GitHub, Play Mode (Play Mode…,
Limited, Constructed), Window and Help (these docs, and this page).

## Sets and cards

| Keys | Action |
| --- | --- |
| `⌘N` | New card (Set ▸ New Card; opens it in the TOML view) |
| `⌘⇧N` | New set: asks for its name, then makes `~/Documents/MTG Sets/<name>` with `set.toml`, `card/`, `card art/` and the card template |
| `⌘O` | Open a set folder |
| `⌃R` / `⌥⌘O` | Switch set: the recent sets picker (also the set's name in the title bar) |
| `⌘⇧O` | Set overview, the set page (also "Set: Overview" in the command palette, or Set overview in the tree) |
| `⌘⇧C` | Cards overview: every card, with the filter row (View ▸ Cards Overview, or Cards overview under `set.toml` in the tree) |
| `⌥⌘C` | Creature overview: the set's creatures (P/T, the P/T grid, stats by mana value) beside the goal set's (View ▸ Creature Overview, or under `set.toml` in the tree) |
| `⌥⌘M` | Mana cost overview: the set's mana costs (curve, pips, X, cost shapes) beside the goal set's (View ▸ Mana Cost Overview, or under `set.toml` in the tree) |
| `⌘⇧I` | Issues: every lint by kind, and the flagged cards (View ▸ Issues, or Issues in the tree) |
| `⌘⇧D` | Play Mode: drafts, games and decks in a window of its own (Play Mode ▸ Play Mode…; [play-mode.md](play-mode.md)) |
| `⌥⌘N` | Set News: the cards, lore, keywords, art styles, print runs and template added, changed and archived, day by day (View ▸ Set News, or Set News in the tree) |
| `⌘Y` | Set history (Set ▸ History…): every commit and its files |
| `⌘,` | Settings (the app menu's Settings…; [settings.md](settings.md)) |
| `⌘⇧R` | Open Print Run or Boosters: the last-used file, else the first, else New Boosters… |
| `⌘⇧E` | Export the set to Cockatrice (`<set>/export/<CODE>.xml`) |
| `⌥⇧⌘P` | File ▸ Print…: the Print page, the active booster file or print run chosen; its Print writes `<set>/export/print/<CODE>-<file>-<paper>.pdf` and opens it in Preview |

## Zoom

One zoom for every tab of every window (View ▸ Zoom In, Zoom Out, Actual
Size; the status bar's − 100% +, where a click on the percentage goes
back to 100%). It runs from 50% to 300% in a browser's steps (50, 67,
75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300) and scales what the
tabs show: text, spacing, thumbnails and card images, the TOML and lore
editors, History's diffs. The docks, the tab bars and the status bar
stay as they are. It is kept in `settings.toml` (`[ui] zoom`,
[settings.md](settings.md)), so the next launch starts with it.

## Card tab and preview

| Keys | Action |
| --- | --- |
| `⌘E` | Card tab: Preview ↔ TOML; print run and booster tabs: List → Preview → TOML |
| `Ctrl+Space` | Card TOML: [show suggestions](writing-toml.md#editing-in-the-app) (↑/↓ to select, Enter to accept, Esc to dismiss) |
| `⌘⇧K` | Show or hide the card's Commands sidebar (Preview only) |
| `⌘⇧F` | A double-faced card in the preview: both sides → the front only → the back only, when both fit; else the other side. A flip card turns upside down |
| `⌘⇧L` | Card ▸ Flag for Review…: flag the card with an optional note (its review thread's first comment), or open a flagged card's Review view to reply; in Constructed, the same for the open deck ([features.md](features.md#flags-for-review)) |
| `⌥⌘→` / `⌥⌘←` | Rotate the card preview a quarter clockwise / counterclockwise (the tab's own, not saved) |
| `⌘A` / `⌘C` | In the History view's diff (after a click in it): select all of it / copy the selection without the gutter (`crate::selectable`; [features.md](features.md)) |

## Layout overlay

Hidden, for tuning the layout (`docs/development.md`, "The layout
overlay"); in no menu.

| Keys | Action |
| --- | --- |
| `⌥⌘⇧L` | Toggle the layout overlay (or start with it on: Settings ▸ Rendering) |
| `⌥[` / `⌥]` | The reference scan 10% less / more opaque |

## Set switcher

| Keys | Action |
| --- | --- |
| `↑` / `↓`, `⌃P` / `⌃N`, `⌃K` / `⌃J` | Choose the previous / next set |
| `↵` | Switch to the set in this window |
| `⌘↵` (or ⌘-click) | Open the set in a new window |
| `Esc` (or a click outside) | Close the switcher |

## Command palette and go to

Both pickers, as the set switcher:

| Keys | Action |
| --- | --- |
| `↑` / `↓`, `⌃P` / `⌃N`, `⌃K` / `⌃J` | Choose the previous / next row |
| `PgUp` / `PgDn` | Move a page |
| `↵` (or a click) | Run the command / open the file |
| `⌘↵` | Go to File: open the file in a split on the right |
| `Esc` (a click outside, or the same keys again) | Close |

## Agent panel

| Keys | Action |
| --- | --- |
| `↵` | Send the message (queue it while the agent answers) |
| `⇧↵` | New line |
| `@` | Reference a file: opens the file picker above the composer |
| `↓` / `↑` (or `⌃N` / `⌃P`), with the picker open | Choose a file |
| `↵` or `⇥`, with the picker open | Insert the file as `@path` |
| `Esc`, with the picker open | Close the picker |

## Agent prompt

The agent's composer edits text as Zed's agent message editor does on
macOS, and so do the app's other text boxes (a review comment, set.toml's
description and archetypes, a keyword's reminder text and example, the
Resolve changes page's AI merge): `crate::textarea_keys`. A long line
wraps on screen into rows; `⌘→` and `⌘←` stop at the row's end or start
first, and pressed there, at the line's. At a row's end the caret sits
after the space the line wrapped at, drawn at the end of that row, and
what you type goes there. `⌘⌫`, `⌘⌦`, `⌃A` and `⌃E` take the whole line
and `⌃K` the rest of the row, as in Zed.

| Keys (macOS) | Windows and Linux | Action |
| --- | --- | --- |
| `⌘→` / `⌘←` | End / Home | End / start of the row, then of the line |
| `⇧⌘→` / `⇧⌘←` (`⌃⇧E` / `⌃⇧A`) | Shift+End / Shift+Home | Select to the end / start of the row, then of the line |
| `⌘↓` / `⌘↑` | Ctrl+End / Ctrl+Home | End / start of the text |
| `⇧⌘↓` / `⇧⌘↑` | Ctrl+Shift+End / Ctrl+Shift+Home | Select to the end / start of the text |
| `⌥→` / `⌥←` | Ctrl+→ / Ctrl+← | Next / previous word (`⇧` selects) |
| `↓` / `↑` | ↓ / ↑ | Next / previous row, wrapped ones too (`⇧` selects) |
| `⌥⌫` / `⌥⌦` | Ctrl+Backspace / Ctrl+Delete | Delete the word before / after |
| `⌘⌫` / `⌘⌦` | | Delete to the start / end of the line (at it, the newline) |
| `⌘A` | Ctrl+A | Select all |
| `⌃A` / `⌃E` | | Start / end of the line |
| `⌃F` / `⌃B` / `⌃N` / `⌃P` | | Right / left / down / up |
| `⌃K` | | Delete to the end of the row, then of the line (at its end, the newline) |
| `⌃D` / `⌃H` | | Delete the character after / before |

`↵` sends and `⇧↵` breaks the line, as above. The TOML and lore
editors stop at wrapped rows too (gpui-component's code editor).

## File tree

Click a row or press `⌃0` (View: Focus Project Panel) and the tree takes
these keys, as Zed's project panel on macOS. A click opens the file and
leaves the keys in the tree; a double click gives them to the file. The
selected row has an outline, apart from the active tab's highlight.

| Keys | Action |
| --- | --- |
| `↓` / `↑` | Next / previous row, into open folders; a file opens as a click opens it, in a preview tab the next one takes the place of |
| `Home` / `End` | First / last row |
| `→` | Open the folder, or go to its first row |
| `←` | Close the folder, or go to the folder the row is in |
| `↵` or `F2` | Rename the row in place (a row that can't be renamed: open it and give the keys to it) |
| `Space` | Open the file and keep its tab, the keys staying in the tree (a folder: open / close it) |
| `⌘⌫` | Move the file to the archive, as its right-click menu does (not folders or `set.toml`) |
| `Esc` | Back to the active tab |
| `Esc` (in "Search") | Clear the search |

A preview tab stays once the keys leave the tree (`Esc`, a click in the
tab), with `Space` or a click on its row, or when pinned.

While renaming (`↵`, `F2`, Rename… in the row's menu or ✎ on hover), the
name is selected without its extension, and the field takes the keys:

| Keys | Action |
| --- | --- |
| `↵` | Rename; a name that can't be used (taken, empty) says why under the field, which stays open |
| `Esc` | Cancel, the keys back in the tree |
| A click outside the field | Rename, as `↵` (a name that can't be used is dropped, saying why) |

The card filter has no keys of its own; the palette's "View: Search Files
and Cards" puts the cursor in the Search box, "View: Filters…" opens the
Filters tab and "View: Clear Filters" clears both.

## Play Mode

- ⌘⇧D (Ctrl+Shift+D): open Play Mode on its start screen, or bring it
  forward as it is, from any window (Play Mode ▸ Play Mode…;
  [play-mode.md](play-mode.md)). Play Mode ▸ Limited and Play Mode ▸
  Constructed (also in the command palette) have no keys.
- ⌃⌘F (F11 on Windows and Linux): enter or leave full screen.
- ⌘W: close the Play Mode window; everything in it is saved.
- D during picks: hide or show the deck and statistics.
- In the deck area, click, ⌘-click, ⇧-click, ⌘A or a box from an empty spot
  selects cards ([as in a deck](play-mode.md#selecting-several-cards)); drag one
  to move them all; Escape selects none; ⌘C copies them as a deck list.
- ⌘Z and ⌘⇧Z: undo and redo changes in the deck area, never a pick.
- Space held and a drag, or a drag with the middle button: move a section's
  cards along; ⌘-scroll or a pinch over it zooms
  ([as in a deck](play-mode.md#moving-around-in-a-section)).
- 1, 2, 3 in Arena: select a card without picking it. Escape clears the selection.
- Enter: pick the selected card for the main deck. Shift+Enter: sideboard.
- A click selects an offer; a double-click picks it for the main deck, and
  moves a card in the deck area between the main deck and the sideboard.
  Hover over a card to preview it; right-click it for its other actions.
- The main deck's land icons, here and in a constructed deck: double-click
  one to add a land, drag it to a section to add one there, right-click it
  to add 5, 10 or 20 or to remove them.

### Games

At the game table (Play Mode's Games page). Each key is one entry in
the game's log; ⌘Z takes back your last one.

- D: draw a card. U: untap everything you control. M: mulligan.
- Space: pass ("your move"). Enter or E: end the turn.
- Tab: turn the table to the other seat (a game between two people).
- Click a card to select it, Shift- or ⌘-click to add more, Escape to clear.
- On the selection: T tap or untap, G graveyard, X exile, H hand,
  B battlefield, S stack, L top of the library (Shift+L the bottom),
  + / − a +1/+1 counter (Option for −1/−1), F turn face down or to the
  other side, N note, A attack and tap (Shift+A without tapping), K block
  (then click the attacker), R reveal.
- Double-click: a land in hand to the battlefield, any other card to the
  stack; the stack's card to where it resolves; a permanent to tap or
  untap; a library to draw. Drag cards between any zones; Shift-drop on a
  library puts them on the bottom.
- Right-click a card, a pile or a log entry for everything else, each
  item with its key: zone moves, Give Control, counters, Note…, Attach
  To… and Unattach, Create a Copy, Edit Card; Draw, Shuffle, Look at
  Top… and Reveal Top Card on a library; Browse and the top card's own
  items on a graveyard or exile; Take Back to Here, Ask Judge and
  Replay from Here on a log entry.
- Attach: Attach To…, then click the permanent (Escape cancels), or drop
  the card on a permanent while holding Option (Alt).
- In Replay: ← and → step through the log, Home and End go to its start
  and its end, Escape returns to the table.

### Constructed

In Play Mode's Constructed view ([Constructed](play-mode.md#constructed)),
the editor's keys for the docks, tabs, panes, views, zoom, search and agent
work as in a set, and:

- ⌘N: New Deck… in the open tab's collection; ⌘⇧N: New Deck Collection…; ⌘⇧C: the
  collection's Cards overview.
- ⌘Z and ⌘⇧Z in a deck's preview: undo and redo changes of its cards
  ([play-mode.md](play-mode.md#undo-in-a-deck)). In its TOML, and any text
  field, they are the text's; in the sidebar they do nothing (a move's Undo
  is in the status bar and the Decks menu).
- In a section of a deck's preview, Space held and a drag, or a drag with the
  middle button, moves its cards along, and ⌘-scroll or a pinch zooms
  ([play-mode.md](play-mode.md#moving-around-in-a-section)).
- `⇧Esc`: the section last clicked in fills the window, or goes back (View ▸
  Expand Deck Area; also in Limited's deck builder); Escape goes back too
  ([play-mode.md](play-mode.md#a-section-that-fills-the-window)).
- H in a deck's preview: draw a sample hand of seven (again for a new
  one). Escape puts it away.
- Enter or F2 on a deck or a collection in the sidebar: rename it; ⌘⌫ on a
  deck: move it to the archive. ⌘C on a deck or a folder of decks, and ⌘V on
  a folder, a collection or a deck: a copy there.
- Drag a deck or a folder of decks to move it, within its collection or to
  another; hold ⌥ (Ctrl on Windows and Linux) to copy it instead
  ([Moving and copying decks](play-mode.md#moving-and-copying-decks)).
- Drag a card from a collection's card overview onto a deck in the sidebar
  (one copy to its main deck) or into a section of a deck's preview in
  another pane. Drag a copy within its section (a sorted section becomes
  Columns), anywhere in a Free section, or to another section.
- Double-click a card: that copy between the main deck and the sideboard
  (from the cards of interest, to the main deck). Delete removes the
  selected cards, or with none selected the copy under the pointer.
  Right-click a card, a column's heading, a deck or a collection for
  everything else.
- Select [several cards](play-mode.md#selecting-several-cards): click, ⌘-click
  (Ctrl) to add or take one, ⇧-click for a range, drag a box from an empty
  spot; ⌘A selects the section, Escape none. Drag one to move them all.
  ⌘C, ⌘X and ⌘V copy, cut and paste them between decks.
- In a collection's Cards overview the same, over its cards: double-click or
  Enter opens a card, the arrows move the selection (with ⇧ they stretch it),
  ⌘C copies the cards to paste into a deck.
