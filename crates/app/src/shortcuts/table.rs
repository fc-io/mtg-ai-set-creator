//! The table of shortcuts: what the page and `docs/shortcuts.md` show.
use super::{Gesture::*, Group, Key, On, Part, Press, Row, Section, Source};

/// A key of the keymap, everywhere.
const fn bound(keys: &'static str, action: &'static str) -> Key {
    Key { press: Press::Keys(keys), source: Source::Bound(action, None), on: On::Every }
}

/// A key of the keymap, in a key context.
const fn within(context: &'static str, keys: &'static str, action: &'static str) -> Key {
    Key { press: Press::Keys(keys), source: Source::Bound(action, Some(context)), on: On::Every }
}

/// A key a view handles itself.
const fn key(keys: &'static str, files: &'static [&'static str]) -> Key {
    Key { press: Press::Keys(keys), source: Source::Handled(files), on: On::Every }
}

/// The mouse, with a key held ("" for none).
const fn mouse(held: &'static str, gesture: super::Gesture, files: &'static [&'static str]) -> Key {
    Key { press: Press::Mouse(held, gesture), source: Source::Handled(files), on: On::Every }
}

/// Of the component library or the system.
const fn other(press: Press) -> Key {
    Key { press, source: Source::Elsewhere, on: On::Every }
}

const fn mac(key: Key) -> Key {
    Key { press: key.press, source: key.source, on: On::Mac }
}

const fn others(key: Key) -> Key {
    Key { press: key.press, source: key.source, on: On::Others }
}

const fn windows(key: Key) -> Key {
    Key { press: key.press, source: key.source, on: On::Windows }
}

const fn linux(key: Key) -> Key {
    Key { press: key.press, source: key.source, on: On::Linux }
}

const fn row(what: &'static str, keys: &'static [Key]) -> Row {
    Row { keys, what, note: "" }
}

impl Row {
    const fn note(self, note: &'static str) -> Row {
        Row { keys: self.keys, what: self.what, note }
    }
}

const fn group(title: &'static str, note: &'static str, rows: &'static [Row]) -> Group {
    Group { title, note, rows }
}

// Key contexts.
const FIELD: &str = "Input";
const AREA: &str = "Textarea > Input";
const TREE: &str = "ProjectPanel && !editing";
const DECK_TREE: &str = "Constructed > ProjectPanel && !editing";
const DECK: &str = "DeckView";
const DRAFT: &str = "DraftView";
const QUICK_ADD: &str = "QuickAdd > Input";
const OVERVIEW: &str = "CollectionCards";
const PLAY: &str = "DraftWindow";

// Files with handlers of their own.
const PICKERS: &[&str] = &["palette/mod.rs", "set_switcher.rs"];
const PALETTE: &[&str] = &["palette/mod.rs"];
const SWITCHER: &[&str] = &["set_switcher.rs"];
const MENTION: &[&str] = &["agent/panel/mention.rs"];
const BAR: &[&str] = &["workspace/menu_bar.rs"];
const SECTION: &[&str] = &["deck_sections/eye.rs"];
const SELECT: &[&str] = &["deck_sections/select.rs", "deck_sections/mod.rs"];
const SELECT_CARDS: &[&str] = &["constructed_view/overview/select.rs", "constructed_view/overview.rs"];
const LANDS: &[&str] = &["deck_sections/lands.rs"];
const DECK_VIEW: &[&str] = &["deck_view/mod.rs"];
const DRAFT_VIEW: &[&str] = &["draft_view/pages.rs"];
const TABLE: &[&str] = &["game_view/input.rs"];
const REPLAY: &[&str] = &["game_view/replay.rs"];
const DIALOGS: &[&str] = &[
    "about_dialog.rs",
    "github/dialog/mod.rs",
    "mse_dialog.rs",
    "photo_dialog.rs",
    "sample_dialog.rs",
    "set_dialog/mod.rs",
    "workspace/constructed/transfer.rs",
    "workspace/render.rs",
    "workspace/set_lock.rs",
    "deck_import/mod.rs",
    "magic_set/dialog/mod.rs",
];
const CONFIRMS: &[&str] = &[
    "about_dialog.rs",
    "mse_dialog.rs",
    "photo_dialog.rs",
    "sample_dialog.rs",
    "workspace/constructed/transfer.rs",
    "workspace/render.rs",
];

const FULL_SCREEN: Row = row(
    "Enter Full Screen",
    &[mac(within(PLAY, "ctrl-cmd-f", "ToggleDraftFullscreen")), others(within(PLAY, "f11", "ToggleDraftFullscreen"))],
)
.note("Again to leave it");

pub static SECTIONS: [Section; 5] = [
    Section { part: Part::Common, title: "Common", groups: COMMON },
    Section { part: Part::SetCreation, title: "Set Creation", groups: SET_CREATION },
    Section { part: Part::Constructed, title: "Constructed", groups: CONSTRUCTED },
    Section { part: Part::Limited, title: "Limited", groups: LIMITED },
    Section { part: Part::Gameplay, title: "Gameplay", groups: GAMEPLAY },
];

const COMMON: &[Group] = &[
    group(
        "Every window",
        "",
        &[
            row("Play Mode", &[bound("secondary-shift-d", "OpenDrafts")])
                .note("Opens its window, or brings it to the front"),
            row("Close Tab", &[bound("secondary-w", "CloseActiveTab")])
                .note("Closes the window where there are no tabs"),
            row("Minimize", &[bound("secondary-m", "MinimizeWindow")]),
            row("Zoom In", &[bound("secondary-+", "ZoomIn"), bound("secondary-=", "ZoomIn")]),
            row("Zoom Out", &[bound("secondary--", "ZoomOut")]),
            row("Actual Size", &[bound("secondary-0", "ResetZoom")]),
            row("Quit", &[bound("secondary-q", "Quit")]),
            row("Zoom the window", &[mouse("", DoubleClick, &["workspace/render.rs"])]).note("On the title bar"),
        ],
    ),
    group(
        "Panels and pages",
        "In a set, in Constructed and in Limited.",
        &[
            row("Command Palette", &[bound("secondary-shift-p", "ToggleCommandPalette")]),
            row("Go to File", &[bound("secondary-p", "GoToFile"), bound("secondary-t", "GoToFile")]),
            row("Settings", &[bound("secondary-,", "OpenSettings")]),
            row("Toggle Project Panel", &[bound("secondary-b", "ToggleLeftDock")]),
            row("Focus Project Panel", &[mac(bound("ctrl-0", "FocusProjectPanel"))]),
            row("Toggle Agent Panel", &[bound("secondary-r", "ToggleRightDock")]),
            row("Focus Agent", &[bound("secondary-shift-a", "FocusAgent")]),
            row("Toggle Preview / TOML", &[bound("secondary-e", "ToggleCardView")])
                .note("Print runs and boosters: List, Preview, TOML"),
            row("Toggle Card Sidebar", &[bound("secondary-shift-k", "ToggleCardSidebar")])
                .note("In Limited, an event’s Commands"),
            row("Flag for Review", &[bound("secondary-shift-l", "FlagForReview")]).note("The open card or deck"),
            row("Reset a panel’s width", &[mouse("", DoubleClick, &["workspace/resize.rs"])]).note("On its edge"),
        ],
    ),
    group(
        "Tabs and panes",
        "In a set, in Constructed and in Limited. Two keys in a row: press the first, let go, then the second.",
        &[
            row("Next Tab", &[bound("secondary-shift-]", "ActivateNextTab"), bound("ctrl-tab", "ActivateNextTab")]),
            row(
                "Previous Tab",
                &[bound("secondary-shift-[", "ActivatePreviousTab"), bound("ctrl-shift-tab", "ActivatePreviousTab")],
            ),
            row("Reopen Closed Tab", &[bound("secondary-shift-t", "ReopenClosedTab")]),
            row("Pin / Unpin", &[bound("secondary-k shift-enter", "TogglePinTab")]),
            row("Close a tab", &[mouse("", MiddleClick, &["workspace/pane_render.rs"])]).note("Not a pinned one"),
            row("Close Others", &[bound("alt-secondary-t", "CloseOtherTabs")]).note("Pinned tabs stay"),
            row("Close Left", &[bound("secondary-k e", "CloseTabsToTheLeft")]),
            row("Close Right", &[bound("secondary-k t", "CloseTabsToTheRight")]),
            row("Close Clean", &[bound("secondary-k u", "CloseCleanTabs")])
                .note("Those with nothing to save and no error"),
            row("Close All", &[bound("secondary-k w", "CloseAllTabs")]).note("Pinned tabs stay"),
            row("Close All Tabs and Panes", &[bound("secondary-k secondary-w", "CloseAllTabsAndPanes")]),
            row("Split Right", &[bound("secondary-\\", "SplitRight"), bound("secondary-k right", "SplitRight")]),
            row("Split Left", &[bound("secondary-k left", "SplitLeft")]),
            row("Split Up", &[bound("secondary-k up", "SplitUp")]),
            row("Split Down", &[bound("secondary-k down", "SplitDown")]),
            row("Focus Left", &[bound("secondary-k secondary-left", "ActivatePaneLeft")]).note("The pane there"),
            row("Focus Right", &[bound("secondary-k secondary-right", "ActivatePaneRight")]),
            row("Focus Up", &[bound("secondary-k secondary-up", "ActivatePaneUp")]),
            row("Focus Down", &[bound("secondary-k secondary-down", "ActivatePaneDown")]),
        ],
    ),
    group(
        "File tree",
        "After a click on a row, or Focus Project Panel.",
        &[
            row("Next row", &[within(TREE, "down", "SelectNextRow")]),
            row("Previous row", &[within(TREE, "up", "SelectPreviousRow")]),
            row("First row", &[within(TREE, "home", "SelectFirstRow")]),
            row("Last row", &[within(TREE, "end", "SelectLastRow")]),
            row("Open the folder", &[within(TREE, "right", "ExpandRow")]).note("Open already: its first row"),
            row("Close the folder", &[within(TREE, "left", "CollapseRow")]).note("Closed already: the folder it is in"),
            row("Open the file and keep its tab", &[within(TREE, "space", "OpenRow")])
                .note("A folder: open or close it"),
            row(
                "Open the file and go to it",
                &[mouse("", DoubleClick, &["workspace/file_tree_row.rs", "workspace/virtual_rows.rs"])],
            ),
            row("Rename", &[within(TREE, "enter", "RenameRow"), within(TREE, "f2", "RenameRow")])
                .note("Enter again renames, Esc cancels"),
            row("Move to the archive", &[within(TREE, "secondary-backspace", "ArchiveRow")]),
            row("Back to the tab", &[within(TREE, "escape", "FocusEditor")]),
        ],
    ),
    group(
        "Command Palette, Go to File and Switch Set",
        "",
        &[
            row("Next row", &[key("down", PICKERS), key("ctrl-n", PICKERS), key("ctrl-j", PICKERS)]),
            row("Previous row", &[key("up", PICKERS), key("ctrl-p", PICKERS), key("ctrl-k", PICKERS)]),
            row("Next page", &[key("pagedown", PALETTE)]),
            row("Previous page", &[key("pageup", PALETTE)]),
            row("Run or open", &[other(Press::Keys("enter"))]),
            row("Open the file in a split on the right", &[key("secondary-enter", PALETTE)]).note("Go to File"),
            row("Close", &[key("escape", PICKERS)]),
        ],
    ),
    group(
        "Agent",
        "In its message box.",
        &[
            row("Send the message", &[other(Press::Keys("enter"))]).note("Queued while the agent answers"),
            row("New line", &[other(Press::Keys("shift-enter"))]),
            row("Reference a file", &[other(Press::Text("@"))]),
            row("Next file", &[key("down", MENTION), key("ctrl-n", MENTION)]).note("In the list @ opens"),
            row("Previous file", &[key("up", MENTION), key("ctrl-p", MENTION)]),
            row("Insert the file", &[key("enter", MENTION), key("tab", MENTION)]),
            row("Close the list", &[key("escape", MENTION)]),
        ],
    ),
    group(
        "Text fields",
        "",
        &[
            row("Undo", &[within(FIELD, "secondary-z", "Undo")]),
            row("Redo", &[mac(within(FIELD, "cmd-shift-z", "Redo")), others(within(FIELD, "ctrl-y", "Redo"))]),
            row("Cut", &[within(FIELD, "secondary-x", "Cut")]),
            row("Copy", &[within(FIELD, "secondary-c", "Copy"), within("Selectable", "secondary-c", "Copy")])
                .note("Also in text to read, such as History’s changes, after a click in it"),
            row("Paste", &[within(FIELD, "secondary-v", "Paste")]),
            row(
                "Select All",
                &[within(FIELD, "secondary-a", "SelectAll"), within("Selectable", "secondary-a", "SelectAll")],
            ),
            row("Next field", &[other(Press::Keys("tab"))]),
            row("Previous field", &[other(Press::Keys("shift-tab"))]),
            row(
                "Previous word",
                &[
                    mac(within(FIELD, "alt-left", "MoveToPreviousWord")),
                    others(within(FIELD, "ctrl-left", "MoveToPreviousWord")),
                ],
            ),
            row(
                "Next word",
                &[
                    mac(within(FIELD, "alt-right", "MoveToNextWord")),
                    others(within(FIELD, "ctrl-right", "MoveToNextWord")),
                ],
            ),
            row(
                "Start of the line",
                &[
                    mac(within(FIELD, "cmd-left", "MoveHome")),
                    within(FIELD, "home", "MoveHome"),
                    mac(within(FIELD, "ctrl-a", "MoveHome")),
                    mac(within(AREA, "ctrl-a", "MoveToLineStart")),
                ],
            ),
            row(
                "End of the line",
                &[
                    mac(within(FIELD, "cmd-right", "MoveEnd")),
                    within(FIELD, "end", "MoveEnd"),
                    mac(within(FIELD, "ctrl-e", "MoveEnd")),
                    mac(within(AREA, "ctrl-e", "MoveToLineEnd")),
                ],
            ),
            row(
                "Start of the text",
                &[mac(within(FIELD, "cmd-up", "MoveToStart")), others(within(FIELD, "ctrl-home", "MoveToStart"))],
            ),
            row(
                "End of the text",
                &[mac(within(FIELD, "cmd-down", "MoveToEnd")), others(within(FIELD, "ctrl-end", "MoveToEnd"))],
            ),
            row("Previous page", &[within(FIELD, "pageup", "MovePageUp")]),
            row("Next page", &[within(FIELD, "pagedown", "MovePageDown")]),
            row("Select as the pointer or the keys above move", &[other(Press::Keys("shift"))]).note("Held"),
            row(
                "Delete the word before",
                &[
                    mac(within(FIELD, "alt-backspace", "DeleteToPreviousWordStart")),
                    others(within(FIELD, "ctrl-backspace", "DeleteToPreviousWordStart")),
                ],
            ),
            row(
                "Delete the word after",
                &[
                    mac(within(FIELD, "alt-delete", "DeleteToNextWordEnd")),
                    others(within(FIELD, "ctrl-delete", "DeleteToNextWordEnd")),
                ],
            ),
            row(
                "Delete to the start of the line",
                &[
                    mac(within(FIELD, "cmd-backspace", "DeleteToBeginningOfLine")),
                    mac(within(AREA, "cmd-backspace", "DeleteToLineStart")),
                ],
            ),
            row(
                "Delete to the end of the line",
                &[
                    mac(within(FIELD, "cmd-delete", "DeleteToEndOfLine")),
                    mac(within(AREA, "cmd-delete", "DeleteToLineEnd")),
                    mac(within(AREA, "ctrl-k", "DeleteToEndOfLine")),
                ],
            ),
            row("Emoji and symbols", &[mac(within(FIELD, "ctrl-cmd-space", "ShowCharacterPalette"))]),
            row("Send a review comment", &[other(Press::Keys("enter"))]).note("With Shift: a new line"),
        ],
    ),
    group(
        "Mac keys in text",
        "In boxes of several lines, such as the agent’s.",
        &[
            row("Right", &[mac(within(AREA, "ctrl-f", "MoveRight"))]),
            row("Left", &[mac(within(AREA, "ctrl-b", "MoveLeft"))]),
            row("Down", &[mac(within(AREA, "ctrl-n", "MoveDown"))]),
            row("Up", &[mac(within(AREA, "ctrl-p", "MoveUp"))]),
            row("Delete the character after", &[mac(within(AREA, "ctrl-d", "Delete"))]),
            row("Delete the character before", &[mac(within(AREA, "ctrl-h", "Backspace"))]),
        ],
    ),
    group(
        "TOML and lore editor",
        "Cards, decks, collections, print runs and lore pages; the text fields’ keys too.",
        &[
            row("Show suggestions", &[within("TomlEditor", "ctrl-space", "ShowCompletions")])
                .note("Cards; the arrows choose, Enter accepts, Esc closes them"),
            row("Find", &[within(FIELD, "secondary-f", "Search")]),
            row("Replace", &[mac(within(FIELD, "cmd-shift-f", "Replace")), others(within(FIELD, "ctrl-h", "Replace"))]),
            row("Indent", &[within(FIELD, "secondary-]", "Indent"), within(FIELD, "tab", "IndentInline")]),
            row("Outdent", &[within(FIELD, "secondary-[", "Outdent"), within(FIELD, "shift-tab", "OutdentInline")]),
            row(
                "Add a cursor above",
                &[
                    mac(within(FIELD, "cmd-alt-up", "AddCursorAbove")),
                    windows(within(FIELD, "ctrl-alt-up", "AddCursorAbove")),
                    linux(within(FIELD, "shift-alt-up", "AddCursorAbove")),
                ],
            ),
            row(
                "Add a cursor below",
                &[
                    mac(within(FIELD, "cmd-alt-down", "AddCursorBelow")),
                    windows(within(FIELD, "ctrl-alt-down", "AddCursorBelow")),
                    linux(within(FIELD, "shift-alt-down", "AddCursorBelow")),
                ],
            ),
            row("Add a cursor", &[other(Press::Mouse("alt", Click))]),
            row("Select a block", &[other(Press::Mouse("alt", Drag))]),
        ],
    ),
    group(
        "Menus, dialogs and dragging",
        "",
        &[
            row("Cancel or close a dialog", &[key("escape", DIALOGS)]),
            row("The dialog’s main button", &[key("enter", CONFIRMS)]),
            row("Move in an open menu", &[other(Press::Keys("up")), other(Press::Keys("down"))]),
            row("Run the menu’s item", &[other(Press::Keys("enter"))]),
            row("Close the menu", &[other(Press::Keys("escape"))]),
            row("Let go of what is dragged", &[key("escape", &["workspace/tree_moves.rs"])]).note("Nothing moves"),
            row("Put the keyboard on the menu bar", &[others(key("alt", BAR))]).note("Alone; again to leave it"),
            row("Open a menu by its letter", &[others(Key { press: Press::Text("Alt+letter"), ..key("", BAR) })])
                .note("The underlined one"),
            row("Next or previous menu", &[others(key("right", BAR)), others(key("left", BAR))]),
            row("Open the menu", &[others(key("down", BAR)), others(key("enter", BAR)), others(key("space", BAR))]),
            row("Leave the menu bar", &[others(key("escape", BAR))]),
        ],
    ),
    group("This page", "", &[row("Clear the search, or close", &[key("escape", &["shortcuts/page.rs"])])]),
];

const SET_CREATION: &[Group] = &[
    group(
        "Sets",
        "",
        &[
            row("New Set", &[bound("secondary-shift-n", "NewSet")]),
            row("Open Set Folder", &[bound("secondary-o", "OpenFolder")]),
            row("Switch Set", &[mac(bound("ctrl-r", "SwitchSet")), bound("alt-secondary-o", "SwitchSet")]),
            row(
                "Open the set in a new window",
                &[other(Press::Keys("secondary-enter")), mouse("secondary", Click, SWITCHER)],
            )
            .note("In Switch Set"),
            row("Set Overview", &[bound("secondary-shift-o", "OpenSetOverview")]),
            row("History", &[bound("secondary-y", "OpenHistory")]),
            row("Set News", &[bound("alt-secondary-n", "OpenNews")]),
        ],
    ),
    group(
        "Cards",
        "",
        &[
            row("New Card", &[bound("secondary-n", "NewCard")]),
            row("Cards Overview", &[bound("secondary-shift-c", "OpenCards")]),
            row("Creature Overview", &[bound("alt-secondary-c", "OpenCreatures")]),
            row("Mana Cost Overview", &[bound("alt-secondary-m", "OpenManaCosts")]),
            row("Issues", &[bound("secondary-shift-i", "OpenIssues")]),
            row("Flip Card", &[bound("secondary-shift-f", "FlipCard")])
                .note("Front, back or both sides, in the preview"),
            row("Rotate Card Clockwise", &[bound("alt-secondary-right", "RotateClockwise")]),
            row("Rotate Card Counterclockwise", &[bound("alt-secondary-left", "RotateCounterclockwise")]),
        ],
    ),
    group(
        "Print and export",
        "",
        &[
            row("Print", &[bound("alt-secondary-shift-p", "Print")]),
            row("Open Print Run or Boosters", &[bound("secondary-shift-r", "OpenPrintRun")]),
            row("Export to Cockatrice", &[bound("secondary-shift-e", "ExportCockatrice")]),
        ],
    ),
    group(
        "Numbers and dialogs",
        "",
        &[
            row("Ten at a time", &[mouse("shift", Click, &["card_tab/run_fields.rs", "goals_view/page.rs"])])
                .note("On − and + in a print run, boosters or the goals"),
            row("Add the set", &[key("secondary-enter", &["magic_set/dialog/mod.rs"])]).note("In Add Magic Set"),
        ],
    ),
    group(
        "Layout overlay",
        "For tuning a card’s layout; in no menu.",
        &[
            row("Toggle Layout Overlay", &[bound("alt-secondary-shift-l", "ToggleLayoutOverlay")]),
            row("The scan more opaque", &[bound("alt-secondary-]", "OverlayMoreOpaque")]),
            row("The scan less opaque", &[bound("alt-secondary-[", "OverlayLessOpaque")]),
        ],
    ),
];

const CONSTRUCTED: &[Group] = &[
    group(
        "Decks and collections",
        "",
        &[
            row("New Deck", &[within("Constructed", "secondary-n", "NewDeck")]),
            row("New Deck Collection", &[within("Constructed", "secondary-shift-n", "NewCollection")]),
            row("Cards Overview", &[within("Constructed", "secondary-shift-c", "OpenFormatCards")]),
            row("Collection Overview", &[within("Constructed", "secondary-shift-o", "OpenCollectionOverview")]),
            row("Copy the deck or folder", &[within(DECK_TREE, "secondary-c", "CopyRow")]).note("In the file tree"),
            row("Paste it there", &[within(DECK_TREE, "secondary-v", "PasteRow")]).note("In the file tree"),
            row(
                "Copy the deck or folder instead of moving it",
                &[
                    mac(mouse("alt", Drag, &["workspace/constructed/transfer.rs"])),
                    others(mouse("ctrl", Drag, &["workspace/constructed/transfer.rs"])),
                ],
            ),
            row("Create the deck", &[key("secondary-enter", &["deck_import/mod.rs"])])
                .note("When importing one; for a file, Enter alone"),
            FULL_SCREEN,
        ],
    ),
    group(
        "Cards in a deck",
        "In a deck’s preview.",
        &[
            row("Undo", &[within(DECK, "secondary-z", "Undo")]),
            row("Redo", &[within(DECK, "secondary-shift-z", "Redo")]),
            row("Add or take one from the selection", &[mouse("secondary", Click, SELECT)]),
            row("Select a range", &[mouse("shift", Click, SELECT)]),
            row(
                "Add a box of cards to the selection",
                &[mouse("shift", Drag, SELECT), mouse("secondary", Drag, SELECT)],
            )
            .note("From an empty spot; without the key, select only those"),
            row("Select All", &[within(DECK, "secondary-a", "SelectAll")]).note("The section’s cards"),
            row("Select none, or put the sample hand away", &[key("escape", DECK_VIEW)]),
            row("Cut", &[within(DECK, "secondary-x", "Cut")]),
            row("Copy", &[within(DECK, "secondary-c", "Copy")]),
            row("Paste", &[within(DECK, "secondary-v", "Paste")]),
            row("Duplicate", &[within(DECK, "secondary-d", "DuplicateCards")])
                .note("The selected cards, or the one under the pointer; the copies are selected"),
            row("Remove the selected cards", &[key("delete", DECK_VIEW), key("backspace", DECK_VIEW)])
                .note("None selected: the one under the pointer"),
            row("Move between the main deck and the sideboard", &[mouse("", DoubleClick, SELECT)]),
            row("Add a land", &[mouse("", DoubleClick, LANDS)]).note("On a land icon"),
            row("Draw a sample hand", &[key("h", DECK_VIEW)]).note("Again for a new one"),
        ],
    ),
    group(
        "Quick add",
        "In the search field at the top of a deck’s section.",
        &[
            row("Quick Add", &[within("Constructed", "secondary-f", "QuickAdd")])
                .note("To the field of the section last used"),
            row("Add the card to this section", &[other(Press::Keys("enter"))]).note("Again for one more"),
            row("Add it to the sideboard", &[within(QUICK_ADD, "shift-enter", "QuickAddToSideboard")]),
            row("Add it to the cards of interest", &[within(QUICK_ADD, "alt-enter", "QuickAddToInterest")]),
            row(
                "Add it to the main deck",
                &[
                    within(QUICK_ADD, "ctrl-enter", "QuickAddToMain"),
                    mac(within(QUICK_ADD, "secondary-enter", "QuickAddToMain")),
                ],
            ),
            row("Show the next or previous card found", &[other(Press::Keys("down")), other(Press::Keys("up"))]),
            row("Clear the field, then leave it", &[other(Press::Keys("escape"))]),
        ],
    ),
    group(
        "Moving around in a deck’s section",
        "Keys act on the highlighted area; gestures act under the pointer.",
        &[
            row("Move its cards along", &[mouse("space", Drag, SECTION), mouse("", MiddleDrag, SECTION)]),
            row(
                "Move the expanded section’s cards along",
                &[mouse("", Scroll, SECTION), mouse("shift", Scroll, SECTION)],
            )
            .note("With Shift, sideways"),
            row("Zoom", &[mouse("secondary", Scroll, SECTION), mouse("", Pinch, SECTION)]),
            row("Zoom Out (active area)", &[within("Constructed", "secondary-1", "ZoomDeckAreaOut")]),
            row("Zoom In (active area)", &[within("Constructed", "secondary-2", "ZoomDeckAreaIn")]),
            row(
                "Expand Deck Area",
                &[
                    within("Constructed", "secondary-shift-enter", "ExpandDeckArea"),
                    within("Constructed", "shift-escape", "ExpandDeckArea"),
                ],
            )
            .note("The section last clicked in fills the window; again to go back"),
            row("Back from the expanded section", &[key("escape", &["workspace/constructed/expand.rs"])]),
        ],
    ),
    group(
        "Collection’s Cards overview",
        "",
        &[
            row("Open the card", &[key("enter", SELECT_CARDS), mouse("", DoubleClick, SELECT_CARDS)]),
            row(
                "Select the next card that way",
                &[
                    key("left", SELECT_CARDS),
                    key("right", SELECT_CARDS),
                    key("up", SELECT_CARDS),
                    key("down", SELECT_CARDS),
                ],
            )
            .note("With Shift, up to it"),
            row("Add or take one from the selection", &[mouse("secondary", Click, SELECT_CARDS)]),
            row("Select a range", &[mouse("shift", Click, SELECT_CARDS)]),
            row(
                "Add a box of cards to the selection",
                &[mouse("shift", Drag, SELECT_CARDS), mouse("secondary", Drag, SELECT_CARDS)],
            ),
            row("Select All", &[within(OVERVIEW, "secondary-a", "SelectAll")]),
            row("Select none", &[key("escape", SELECT_CARDS)]),
            row("Copy", &[within(OVERVIEW, "secondary-c", "Copy")]).note("To paste into a deck"),
        ],
    ),
];

const LIMITED: &[Group] = &[
    group("Pick order", "", &[row("Edit the card", &[mouse("", DoubleClick, &["draft_view/pick_order.rs"])])]),
    group(
        "Picking cards",
        "",
        &[
            row("Pick for the main deck", &[key("enter", DRAFT_VIEW), mouse("", DoubleClick, &["draft_view/play.rs"])])
                .note("Enter picks the selected card"),
            row("Pick for the sideboard", &[key("shift-enter", DRAFT_VIEW)]),
            row(
                "Select the first, second or third card",
                &[key("1", DRAFT_VIEW), key("2", DRAFT_VIEW), key("3", DRAFT_VIEW)],
            )
            .note("Arena"),
            row("Clear the selection", &[key("escape", DRAFT_VIEW)]),
            row("Hide or show the deck and statistics", &[key("d", DRAFT_VIEW)]).note("While picking"),
            FULL_SCREEN,
        ],
    ),
    group(
        "Deck area",
        "",
        &[
            row("Undo", &[within(DRAFT, "secondary-z", "Undo")]).note("Changes in the deck area, never a pick"),
            row("Redo", &[within(DRAFT, "secondary-shift-z", "Redo")]),
            row("Add or take one from the selection", &[mouse("secondary", Click, SELECT)]),
            row("Select a range", &[mouse("shift", Click, SELECT)]),
            row(
                "Add a box of cards to the selection",
                &[mouse("shift", Drag, SELECT), mouse("secondary", Drag, SELECT)],
            )
            .note("From an empty spot; without the key, select only those"),
            row("Select All", &[within(DRAFT, "secondary-a", "SelectAll")]).note("The section’s cards"),
            row("Select none", &[key("escape", DRAFT_VIEW)]),
            row("Copy", &[within(DRAFT, "secondary-c", "Copy")]).note("As a deck list"),
            row("Duplicate added lands", &[within(DRAFT, "secondary-d", "DuplicateCards")])
                .note("The selected ones, or the one under the pointer"),
            row("Move between the main deck and the sideboard", &[mouse("", DoubleClick, SELECT)]),
            row("Add a land", &[mouse("", DoubleClick, LANDS)]).note("On a land icon"),
            row("Remove added lands", &[key("delete", DRAFT_VIEW), key("backspace", DRAFT_VIEW)])
                .note("The selected ones, or the one under the pointer"),
        ],
    ),
    group(
        "Moving around in a section",
        "Keys act on the highlighted area; gestures act under the pointer.",
        &[
            row("Move its cards along", &[mouse("space", Drag, SECTION), mouse("", MiddleDrag, SECTION)]),
            row("Zoom", &[mouse("secondary", Scroll, SECTION), mouse("", Pinch, SECTION)]),
            row("Zoom Out (active area)", &[within(DRAFT, "secondary-1", "ZoomDeckAreaOut")]),
            row("Zoom In (active area)", &[within(DRAFT, "secondary-2", "ZoomDeckAreaIn")]),
            row(
                "Expand Deck Area",
                &[
                    within(DRAFT, "secondary-shift-enter", "ExpandDeckArea"),
                    within(DRAFT, "shift-escape", "ExpandDeckArea"),
                ],
            )
            .note("The section last clicked in fills the window; again to go back"),
            row("Back from the expanded section", &[key("escape", DRAFT_VIEW)]),
        ],
    ),
];

const GAMEPLAY: &[Group] = &[
    group(
        "Turn",
        "At the game table.",
        &[
            row("Draw a card", &[key("d", TABLE), mouse("", DoubleClick, &["game_view/zones.rs"])])
                .note("Double-click your library"),
            row("Untap everything", &[key("u", TABLE)]),
            row("Mulligan", &[key("m", TABLE)]),
            row("Pass", &[key("space", TABLE)]),
            row("End the turn", &[key("enter", TABLE), key("e", TABLE)]),
            row("Undo your last action", &[key("secondary-z", TABLE)]),
            row("Turn the table to the other seat", &[within("GameTable", "tab", "TurnTable")])
                .note("A game between two people"),
            row("Show the hand", &[key("space", TABLE), key("enter", TABLE)])
                .note("When the table is covered between two people"),
            FULL_SCREEN,
        ],
    ),
    group(
        "Selecting cards",
        "",
        &[
            row(
                "Add or take one from the selection",
                &[mouse("shift", Click, &["game_view/object.rs"]), mouse("secondary", Click, &["game_view/object.rs"])],
            ),
            row("Clear the selection, or cancel", &[key("escape", TABLE)]),
        ],
    ),
    group(
        "The selected cards",
        "",
        &[
            row("Tap or untap", &[key("t", TABLE)]),
            row("Attack", &[key("a", TABLE)]).note("And tap"),
            row("Attack without tapping", &[key("shift-a", TABLE)]),
            row("Block", &[key("k", TABLE)]).note("Then click the attacker"),
            row("To the battlefield", &[key("b", TABLE)]),
            row("To the stack", &[key("s", TABLE)]),
            row("To the graveyard", &[key("g", TABLE)]),
            row("To exile", &[key("x", TABLE)]),
            row("To the hand", &[key("h", TABLE)]),
            row("To the top of the library", &[key("l", TABLE)]),
            row("To the bottom of the library", &[key("shift-l", TABLE)]),
            row("Add a +1/+1 counter", &[key("+", TABLE)]),
            row("Remove a +1/+1 counter", &[key("-", TABLE)]),
            row("Add a −1/−1 counter", &[key("alt-+", TABLE)]),
            row("Remove a −1/−1 counter", &[key("alt--", TABLE)]),
            row("Turn face down, or to the other side", &[key("f", TABLE)]),
            row("Reveal", &[key("r", TABLE)]),
            row("Note", &[key("n", TABLE)]),
        ],
    ),
    group(
        "With the mouse",
        "",
        &[
            row("Play, resolve or tap", &[mouse("", DoubleClick, &["game_view/object.rs"])])
                .note("From the hand, on the stack, on the battlefield"),
            row("Put on the bottom of the library", &[mouse("shift", Drop, &["game_view/zones.rs"])])
                .note("On the library"),
            row("Attach to a permanent", &[mouse("alt", Drop, &["game_view/object.rs"])]).note("On the permanent"),
        ],
    ),
    group(
        "Replay",
        "",
        &[
            row("Step back", &[key("left", REPLAY)]),
            row("Step forward", &[key("right", REPLAY)]),
            row("The start", &[key("home", REPLAY)]),
            row("The end", &[key("end", REPLAY)]),
            row("Back to the table", &[key("escape", REPLAY)]),
        ],
    ),
];
