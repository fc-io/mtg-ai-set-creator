# Shortcuts

Every keyboard shortcut of the app, and what the mouse does with a key
held, as **Help ▸ Keyboard Shortcuts** shows them in the app: the same five
sections, with your system's keys and a search. The window opens at the
section of the window you came from.

On a Mac, `⌘` is Command, `⌥` Option, `⌃` Control and `⇧` Shift. Two keys in
a row, such as `⌘K E`, are pressed one after the other: let go of the first.

[Common](#common) · [Set Creation](#set-creation) ·
[Constructed](#constructed) · [Limited](#limited) · [Gameplay](#gameplay) ·
[More about some of them](#more-about-some-of-them)

<!-- The table below is written from crates/app/src/shortcuts/table.rs: change it there. -->

## Common

### Every window

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Play Mode (Opens its window, or brings it to the front) | `⌘⇧D` | `Ctrl+Shift+D` |
| Close Tab (Closes the window where there are no tabs) | `⌘W` | `Ctrl+W` |
| Minimize | `⌘M` | `Ctrl+M` |
| Zoom In | `⌘+`, `⌘=` | `Ctrl++`, `Ctrl+=` |
| Zoom Out | `⌘−` | `Ctrl+-` |
| Actual Size | `⌘0` | `Ctrl+0` |
| Quit | `⌘Q` | `Ctrl+Q` |
| Zoom the window (On the title bar) | `Double-click` | `Double-click` |

### Panels and pages

In a set, in Constructed and in Limited.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Command Palette | `⌘⇧P` | `Ctrl+Shift+P` |
| Go to File | `⌘P`, `⌘T` | `Ctrl+P`, `Ctrl+T` |
| Settings | `⌘,` | `Ctrl+,` |
| Toggle Project Panel | `⌘B` | `Ctrl+B` |
| Focus Project Panel | `⌃0` |  |
| Toggle Agent Panel | `⌘R` | `Ctrl+R` |
| Focus Agent | `⌘⇧A` | `Ctrl+Shift+A` |
| Toggle Preview / TOML (Print runs and boosters: List, Preview, TOML) | `⌘E` | `Ctrl+E` |
| Toggle Card Sidebar (In Limited, an event’s Commands) | `⌘⇧K` | `Ctrl+Shift+K` |
| Flag for Review (The open card or deck) | `⌘⇧L` | `Ctrl+Shift+L` |
| Reset a panel’s width (On its edge) | `Double-click` | `Double-click` |

### Tabs and panes

In a set, in Constructed and in Limited. Two keys in a row: press the first, let go, then the second.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Next Tab | `⌘⇧]`, `⌃Tab` | `Ctrl+Shift+]`, `Ctrl+Tab` |
| Previous Tab | `⌘⇧[`, `⌃⇧Tab` | `Ctrl+Shift+[`, `Ctrl+Shift+Tab` |
| Reopen Closed Tab | `⌘⇧T` | `Ctrl+Shift+T` |
| Pin / Unpin | `⌘K ⇧↵` | `Ctrl+K Shift+Enter` |
| Close a tab (Not a pinned one) | `Middle-click` | `Middle-click` |
| Close Others (Pinned tabs stay) | `⌥⌘T` | `Ctrl+Alt+T` |
| Close Left | `⌘K E` | `Ctrl+K E` |
| Close Right | `⌘K T` | `Ctrl+K T` |
| Close Clean (Those with nothing to save and no error) | `⌘K U` | `Ctrl+K U` |
| Close All (Pinned tabs stay) | `⌘K W` | `Ctrl+K W` |
| Close All Tabs and Panes | `⌘K ⌘W` | `Ctrl+K Ctrl+W` |
| Split Right | `⌘\`, `⌘K →` | `Ctrl+\`, `Ctrl+K Right` |
| Split Left | `⌘K ←` | `Ctrl+K Left` |
| Split Up | `⌘K ↑` | `Ctrl+K Up` |
| Split Down | `⌘K ↓` | `Ctrl+K Down` |
| Focus Left (The pane there) | `⌘K ⌘←` | `Ctrl+K Ctrl+Left` |
| Focus Right | `⌘K ⌘→` | `Ctrl+K Ctrl+Right` |
| Focus Up | `⌘K ⌘↑` | `Ctrl+K Ctrl+Up` |
| Focus Down | `⌘K ⌘↓` | `Ctrl+K Ctrl+Down` |

### File tree

After a click on a row, or Focus Project Panel.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Next row | `↓` | `Down` |
| Previous row | `↑` | `Up` |
| First row | `Home` | `Home` |
| Last row | `End` | `End` |
| Open the folder (Open already: its first row) | `→` | `Right` |
| Close the folder (Closed already: the folder it is in) | `←` | `Left` |
| Open the file and keep its tab (A folder: open or close it) | `Space` | `Space` |
| Open the file and go to it | `Double-click` | `Double-click` |
| Rename (Enter again renames, Esc cancels) | `↵`, `F2` | `Enter`, `F2` |
| Move to the archive | `⌘⌫` | `Ctrl+Backspace` |
| Back to the tab | `Esc` | `Esc` |

### Command Palette, Go to File and Switch Set

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Next row | `↓`, `⌃N`, `⌃J` | `Down`, `Ctrl+N`, `Ctrl+J` |
| Previous row | `↑`, `⌃P`, `⌃K` | `Up`, `Ctrl+P`, `Ctrl+K` |
| Next page | `Page Down` | `Page Down` |
| Previous page | `Page Up` | `Page Up` |
| Run or open | `↵` | `Enter` |
| Open the file in a split on the right (Go to File) | `⌘↵` | `Ctrl+Enter` |
| Close | `Esc` | `Esc` |

### Agent

In its message box.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Send the message (Queued while the agent answers) | `↵` | `Enter` |
| New line | `⇧↵` | `Shift+Enter` |
| Reference a file | `@` | `@` |
| Next file (In the list @ opens) | `↓`, `⌃N` | `Down`, `Ctrl+N` |
| Previous file | `↑`, `⌃P` | `Up`, `Ctrl+P` |
| Insert the file | `↵`, `Tab` | `Enter`, `Tab` |
| Close the list | `Esc` | `Esc` |

### Text fields

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Undo | `⌘Z` | `Ctrl+Z` |
| Redo | `⌘⇧Z` | `Ctrl+Y` |
| Cut | `⌘X` | `Ctrl+X` |
| Copy (Also in text to read, such as History’s changes, after a click in it) | `⌘C` | `Ctrl+C` |
| Paste | `⌘V` | `Ctrl+V` |
| Select All | `⌘A` | `Ctrl+A` |
| Next field | `Tab` | `Tab` |
| Previous field | `⇧Tab` | `Shift+Tab` |
| Previous word | `⌥←` | `Ctrl+Left` |
| Next word | `⌥→` | `Ctrl+Right` |
| Start of the line | `⌘←`, `Home`, `⌃A` | `Home` |
| End of the line | `⌘→`, `End`, `⌃E` | `End` |
| Start of the text | `⌘↑` | `Ctrl+Home` |
| End of the text | `⌘↓` | `Ctrl+End` |
| Previous page | `Page Up` | `Page Up` |
| Next page | `Page Down` | `Page Down` |
| Select as the pointer or the keys above move (Held) | `⇧` | `Shift` |
| Delete the word before | `⌥⌫` | `Ctrl+Backspace` |
| Delete the word after | `⌥Delete` | `Ctrl+Delete` |
| Delete to the start of the line | `⌘⌫` |  |
| Delete to the end of the line | `⌘Delete`, `⌃K` |  |
| Emoji and symbols | `⌃⌘Space` |  |
| Send a review comment (With Shift: a new line) | `↵` | `Enter` |

### Mac keys in text

In boxes of several lines, such as the agent’s.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Right | `⌃F` |  |
| Left | `⌃B` |  |
| Down | `⌃N` |  |
| Up | `⌃P` |  |
| Delete the character after | `⌃D` |  |
| Delete the character before | `⌃H` |  |

### TOML and lore editor

Cards, decks, collections, print runs and lore pages; the text fields’ keys too.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Show suggestions (Cards; the arrows choose, Enter accepts, Esc closes them) | `⌃Space` | `Ctrl+Space` |
| Find | `⌘F` | `Ctrl+F` |
| Replace | `⌘⇧F` | `Ctrl+H` |
| Indent | `⌘]`, `Tab` | `Ctrl+]`, `Tab` |
| Outdent | `⌘[`, `⇧Tab` | `Ctrl+[`, `Shift+Tab` |
| Add a cursor above | `⌥⌘↑` | `Ctrl+Alt+Up` (Windows), `Alt+Shift+Up` (Linux) |
| Add a cursor below | `⌥⌘↓` | `Ctrl+Alt+Down` (Windows), `Alt+Shift+Down` (Linux) |
| Add a cursor | `⌥-click` | `Alt+click` |
| Select a block | `⌥-drag` | `Alt+drag` |

### Menus, dialogs and dragging

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Cancel or close a dialog | `Esc` | `Esc` |
| The dialog’s main button | `↵` | `Enter` |
| Move in an open menu | `↑`, `↓` | `Up`, `Down` |
| Run the menu’s item | `↵` | `Enter` |
| Close the menu | `Esc` | `Esc` |
| Let go of what is dragged (Nothing moves) | `Esc` | `Esc` |
| Put the keyboard on the menu bar (Alone; again to leave it) |  | `Alt` |
| Open a menu by its letter (The underlined one) |  | `Alt+letter` |
| Next or previous menu |  | `Right`, `Left` |
| Open the menu |  | `Down`, `Enter`, `Space` |
| Leave the menu bar |  | `Esc` |

### This page

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Clear the search, or close | `Esc` | `Esc` |

## Set Creation

### Sets

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| New Set | `⌘⇧N` | `Ctrl+Shift+N` |
| Open Set Folder | `⌘O` | `Ctrl+O` |
| Switch Set | `⌃R`, `⌥⌘O` | `Ctrl+Alt+O` |
| Open the set in a new window (In Switch Set) | `⌘↵`, `⌘-click` | `Ctrl+Enter`, `Ctrl+click` |
| Set Overview | `⌘⇧O` | `Ctrl+Shift+O` |
| History | `⌘Y` | `Ctrl+Y` |
| Set News | `⌥⌘N` | `Ctrl+Alt+N` |

### Cards

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| New Card | `⌘N` | `Ctrl+N` |
| Cards Overview | `⌘⇧C` | `Ctrl+Shift+C` |
| Creature Overview | `⌥⌘C` | `Ctrl+Alt+C` |
| Mana Cost Overview | `⌥⌘M` | `Ctrl+Alt+M` |
| Issues | `⌘⇧I` | `Ctrl+Shift+I` |
| Flip Card (Front, back or both sides, in the preview) | `⌘⇧F` | `Ctrl+Shift+F` |
| Rotate Card Clockwise | `⌥⌘→` | `Ctrl+Alt+Right` |
| Rotate Card Counterclockwise | `⌥⌘←` | `Ctrl+Alt+Left` |

### Print and export

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Print | `⌥⌘⇧P` | `Ctrl+Alt+Shift+P` |
| Open Print Run or Boosters | `⌘⇧R` | `Ctrl+Shift+R` |
| Export to Cockatrice | `⌘⇧E` | `Ctrl+Shift+E` |

### Numbers and dialogs

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Ten at a time (On − and + in a print run, boosters or the goals) | `⇧-click` | `Shift+click` |
| Add the set (In Add Magic Set) | `⌘↵` | `Ctrl+Enter` |

### Layout overlay

For tuning a card’s layout; in no menu.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Toggle Layout Overlay | `⌥⌘⇧L` | `Ctrl+Alt+Shift+L` |
| The scan more opaque | `⌥⌘]` | `Ctrl+Alt+]` |
| The scan less opaque | `⌥⌘[` | `Ctrl+Alt+[` |

## Constructed

### Decks and collections

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| New Deck | `⌘N` | `Ctrl+N` |
| New Deck Collection | `⌘⇧N` | `Ctrl+Shift+N` |
| Cards Overview | `⌘⇧C` | `Ctrl+Shift+C` |
| Collection Overview | `⌘⇧O` | `Ctrl+Shift+O` |
| Copy the deck or folder (In the file tree) | `⌘C` | `Ctrl+C` |
| Paste it there (In the file tree) | `⌘V` | `Ctrl+V` |
| Copy the deck or folder instead of moving it | `⌥-drag` | `Ctrl+drag` |
| Create the deck (When importing one; for a file, Enter alone) | `⌘↵` | `Ctrl+Enter` |
| Enter Full Screen (Again to leave it) | `⌃⌘F` | `F11` |

### Cards in a deck

In a deck’s preview.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Undo | `⌘Z` | `Ctrl+Z` |
| Redo | `⌘⇧Z` | `Ctrl+Shift+Z` |
| Add or take one from the selection | `⌘-click` | `Ctrl+click` |
| Select a range | `⇧-click` | `Shift+click` |
| Add a box of cards to the selection (From an empty spot; without the key, select only those) | `⇧-drag`, `⌘-drag` | `Shift+drag`, `Ctrl+drag` |
| Select All (The section’s cards) | `⌘A` | `Ctrl+A` |
| Select none, or put the sample hand away | `Esc` | `Esc` |
| Cut | `⌘X` | `Ctrl+X` |
| Copy | `⌘C` | `Ctrl+C` |
| Paste | `⌘V` | `Ctrl+V` |
| Duplicate (The selected cards, or the one under the pointer; the copies are selected) | `⌘D` | `Ctrl+D` |
| Remove the selected cards (None selected: the one under the pointer) | `Delete`, `⌫` | `Delete`, `Backspace` |
| Move between the main deck and the sideboard | `Double-click` | `Double-click` |
| Add a land (On a land icon) | `Double-click` | `Double-click` |
| Draw a sample hand (Again for a new one) | `H` | `H` |

### Quick add

In the search field at the top of a deck’s section.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Quick Add (To the field of the section last used) | `⌘F` | `Ctrl+F` |
| Add the card to this section (Again for one more) | `↵` | `Enter` |
| Add it to the sideboard | `⇧↵` | `Shift+Enter` |
| Add it to the cards of interest | `⌥↵` | `Alt+Enter` |
| Add it to the main deck | `⌃↵`, `⌘↵` | `Ctrl+Enter` |
| Show the next or previous card found | `↓`, `↑` | `Down`, `Up` |
| Clear the field, then leave it | `Esc` | `Esc` |

### Moving around in a deck’s section

Keys act on the highlighted area; gestures act under the pointer.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Move its cards along | `Space-drag`, `Middle-button drag` | `Space+drag`, `Middle-button drag` |
| Move the expanded section’s cards along (With Shift, sideways) | `Scroll`, `⇧-scroll` | `Scroll`, `Shift+scroll` |
| Zoom | `⌘-scroll`, `Pinch` | `Ctrl+scroll`, `Pinch` |
| Zoom Out (active area) | `⌘1` | `Ctrl+1` |
| Zoom In (active area) | `⌘2` | `Ctrl+2` |
| Expand Deck Area (The section last clicked in fills the window; again to go back) | `⌘⇧↵`, `⇧Esc` | `Ctrl+Shift+Enter`, `Shift+Esc` |
| Back from the expanded section | `Esc` | `Esc` |

### Collection’s Cards overview

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Open the card | `↵`, `Double-click` | `Enter`, `Double-click` |
| Select the next card that way (With Shift, up to it) | `←`, `→`, `↑`, `↓` | `Left`, `Right`, `Up`, `Down` |
| Add or take one from the selection | `⌘-click` | `Ctrl+click` |
| Select a range | `⇧-click` | `Shift+click` |
| Add a box of cards to the selection | `⇧-drag`, `⌘-drag` | `Shift+drag`, `Ctrl+drag` |
| Select All | `⌘A` | `Ctrl+A` |
| Select none | `Esc` | `Esc` |
| Copy (To paste into a deck) | `⌘C` | `Ctrl+C` |

## Limited

### Pick order

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Edit the card | `Double-click` | `Double-click` |

### Picking cards

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Pick for the main deck (Enter picks the selected card) | `↵`, `Double-click` | `Enter`, `Double-click` |
| Pick for the sideboard | `⇧↵` | `Shift+Enter` |
| Select the first, second or third card (Arena) | `1`, `2`, `3` | `1`, `2`, `3` |
| Clear the selection | `Esc` | `Esc` |
| Hide or show the deck and statistics (While picking) | `D` | `D` |
| Enter Full Screen (Again to leave it) | `⌃⌘F` | `F11` |

### Deck area

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Undo (Changes in the deck area, never a pick) | `⌘Z` | `Ctrl+Z` |
| Redo | `⌘⇧Z` | `Ctrl+Shift+Z` |
| Add or take one from the selection | `⌘-click` | `Ctrl+click` |
| Select a range | `⇧-click` | `Shift+click` |
| Add a box of cards to the selection (From an empty spot; without the key, select only those) | `⇧-drag`, `⌘-drag` | `Shift+drag`, `Ctrl+drag` |
| Select All (The section’s cards) | `⌘A` | `Ctrl+A` |
| Select none | `Esc` | `Esc` |
| Copy (As a deck list) | `⌘C` | `Ctrl+C` |
| Duplicate added lands (The selected ones, or the one under the pointer) | `⌘D` | `Ctrl+D` |
| Move between the main deck and the sideboard | `Double-click` | `Double-click` |
| Add a land (On a land icon) | `Double-click` | `Double-click` |
| Remove added lands (The selected ones, or the one under the pointer) | `Delete`, `⌫` | `Delete`, `Backspace` |

### Moving around in a section

Keys act on the highlighted area; gestures act under the pointer.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Move its cards along | `Space-drag`, `Middle-button drag` | `Space+drag`, `Middle-button drag` |
| Zoom | `⌘-scroll`, `Pinch` | `Ctrl+scroll`, `Pinch` |
| Zoom Out (active area) | `⌘1` | `Ctrl+1` |
| Zoom In (active area) | `⌘2` | `Ctrl+2` |
| Expand Deck Area (The section last clicked in fills the window; again to go back) | `⌘⇧↵`, `⇧Esc` | `Ctrl+Shift+Enter`, `Shift+Esc` |
| Back from the expanded section | `Esc` | `Esc` |

## Gameplay

### Turn

At the game table.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Draw a card (Double-click your library) | `D`, `Double-click` | `D`, `Double-click` |
| Untap everything | `U` | `U` |
| Mulligan | `M` | `M` |
| Pass | `Space` | `Space` |
| End the turn | `↵`, `E` | `Enter`, `E` |
| Undo your last action | `⌘Z` | `Ctrl+Z` |
| Turn the table to the other seat (A game between two people) | `Tab` | `Tab` |
| Show the hand (When the table is covered between two people) | `Space`, `↵` | `Space`, `Enter` |
| Enter Full Screen (Again to leave it) | `⌃⌘F` | `F11` |

### Selecting cards

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Add or take one from the selection | `⇧-click`, `⌘-click` | `Shift+click`, `Ctrl+click` |
| Clear the selection, or cancel | `Esc` | `Esc` |

### The selected cards

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Tap or untap | `T` | `T` |
| Attack (And tap) | `A` | `A` |
| Attack without tapping | `⇧A` | `Shift+A` |
| Block (Then click the attacker) | `K` | `K` |
| To the battlefield | `B` | `B` |
| To the stack | `S` | `S` |
| To the graveyard | `G` | `G` |
| To exile | `X` | `X` |
| To the hand | `H` | `H` |
| To the top of the library | `L` | `L` |
| To the bottom of the library | `⇧L` | `Shift+L` |
| Add a +1/+1 counter | `+` | `+` |
| Remove a +1/+1 counter | `−` | `-` |
| Add a −1/−1 counter | `⌥+` | `Alt++` |
| Remove a −1/−1 counter | `⌥−` | `Alt+-` |
| Turn face down, or to the other side | `F` | `F` |
| Reveal | `R` | `R` |
| Note | `N` | `N` |

### With the mouse

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Play, resolve or tap (From the hand, on the stack, on the battlefield) | `Double-click` | `Double-click` |
| Put on the bottom of the library (On the library) | `⇧-drop` | `Shift+drop` |
| Attach to a permanent (On the permanent) | `⌥-drop` | `Alt+drop` |

### Replay

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Step back | `←` | `Left` |
| Step forward | `→` | `Right` |
| The start | `Home` | `Home` |
| The end | `End` | `End` |
| Back to the table | `Esc` | `Esc` |

<!-- End of the table. -->

## More about some of them

### Zoom

One zoom for every tab of every window (View ▸ Zoom In, Zoom Out, Actual
Size; the status bar's − 100% +, where a click on the percentage goes
back to 100%). It runs from 50% to 300% in a browser's steps (50, 67,
75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300) and scales what the
tabs show: text, spacing, thumbnails and card images, the TOML and lore
editors, History's diffs. The docks, the tab bars and the status bar
stay as they are. It is kept in `settings.toml` (`[ui] zoom`,
[settings.md](settings.md)), so the next launch starts with it. A deck
section's own zoom is apart from it
([play-mode.md](play-mode.md#moving-around-in-a-section)).

### Agent prompt

The agent's composer edits text as Zed's agent message editor does on
macOS, and so do the app's other text boxes (a review comment, set.toml's
description and archetypes, a keyword's reminder text and example, the
Resolve changes page's AI merge): `crate::textarea_keys`. A long line
wraps on screen into rows; `⌘→` and `⌘←` stop at the row's end or start
first, and pressed there, at the line's. At a row's end the caret sits
after the space the line wrapped at, drawn at the end of that row, and
what you type goes there. `⌘⌫`, `⌘⌦`, `⌃A` and `⌃E` take the whole line
and `⌃K` the rest of the row, as in Zed. The TOML and lore editors stop
at wrapped rows too (gpui-component's code editor).

### Rows in the file tree

A click opens the file and leaves the keys in the tree; a double click
gives them to the file. The selected row has an outline, apart from the
active tab's highlight. A file the arrows go to opens in a preview tab,
which the next one takes the place of; it stays once the keys leave the
tree (`Esc`, a click in the tab), with `Space` or a click on its row, or
when pinned.

While renaming, the name is selected without its extension. A name that
can't be used (taken, empty) says why under the field, which stays open; a
click outside the field renames as `↵` does.

The card filter has no keys of its own; the palette's "View: Search Files
and Cards" puts the cursor in the Search box, "View: Filters…" opens the
Filters tab and "View: Clear Filters" clears both.

### The menu bar on Windows and Linux

It is in the window's title bar ([features.md](features.md)): Alt+F, Alt+E,
Alt+V, Alt+C, Alt+S, Alt+P, Alt+G, Alt+M, Alt+W and Alt+H open File, Edit,
View, Card, Set, Print, GitHub, Play Mode (its M: Print has the P), Window
and Help.

### Without the keyboard

A right-click on a card, a pile, a log entry, a deck, a column's heading or
a row of the tree has everything else, with each item's key. Cards drag
between sections, zones and decks ([play-mode.md](play-mode.md)); a
constructed deck's keys and selection are in
[Selecting several cards](play-mode.md#selecting-several-cards), copies of
decks in [Moving and copying decks](play-mode.md#moving-and-copying-decks).
