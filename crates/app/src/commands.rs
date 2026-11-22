//! Every command of the app in one table, [`COMMANDS`]: the command
//! palette (`⌘⇧P`, [`crate::palette`]) lists it, each with the keys the
//! keymap gives its action (`workspace::bind_keys`), so a command needs no
//! shortcut written here. A new command is one line: its name as
//! "Context: Name", when it applies ([`When`]) and the action it
//! dispatches (any GPUI action the workspace handles), and, for a menu
//! item, where it goes in the menu bar ([`Command::menu`]; the menus are
//! built from this table in [`crate::menus`]).
//!
//! Recently run commands float to the top of the palette ([`History`],
//! kept beside the recent sets).

use std::path::PathBuf;

use gpui_kit::*;
use serde::{Deserialize, Serialize};

use crate::workspace::*;
use MenuBar::{
    App as AppMenu, Card as CardMenu, Edit, File, GitHub, Help, Print as PrintMenu, Set, View as ViewMenu, Window,
};
use gpui_kit::component::input;

/// When a command applies: the palette leaves out the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Always,
    /// The active tab is a card file.
    Card,
    /// The active tab zooms: a card's preview or the print preview.
    Zoomable,
    /// The set still has the older `cards/` or `art/` folder.
    LegacyFolders,
    /// Never in the palette: a menu item only (the palette itself).
    MenuOnly,
}

/// What the palette knows of the window when it opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    pub card: bool,
    pub zoomable: bool,
    pub legacy_folders: bool,
}

impl When {
    pub fn applies(self, scope: Scope) -> bool {
        match self {
            When::Always => true,
            When::Card => scope.card,
            When::Zoomable => scope.zoomable,
            When::LegacyFolders => scope.legacy_folders,
            When::MenuOnly => false,
        }
    }
}

/// The menus of the menu bar, in its order; one with no items isn't
/// shown. `App` is the application menu (macOS's first).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MenuBar {
    App,
    File,
    Edit,
    View,
    Card,
    Set,
    Print,
    GitHub,
    Window,
    Help,
}

impl MenuBar {
    pub const ALL: [MenuBar; 10] = [
        MenuBar::App,
        MenuBar::File,
        MenuBar::Edit,
        MenuBar::View,
        MenuBar::Card,
        MenuBar::Set,
        MenuBar::Print,
        MenuBar::GitHub,
        MenuBar::Window,
        MenuBar::Help,
    ];

    pub fn title(self) -> &'static str {
        match self {
            MenuBar::App => crate::APP_NAME,
            MenuBar::File => "File",
            MenuBar::Edit => "Edit",
            MenuBar::View => "View",
            MenuBar::Card => "Card",
            MenuBar::Set => "Set",
            MenuBar::Print => "Print",
            MenuBar::GitHub => "GitHub",
            // macOS lists the open windows in the menu named "Window".
            MenuBar::Window => "Window",
            MenuBar::Help => "Help",
        }
    }
}

/// Where a command shows in the menu bar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct MenuSpot {
    pub menu: MenuBar,
    /// Its place in the menu: items go in ascending order.
    pub order: u16,
    /// A separator goes before it.
    pub separated: bool,
    /// Its label when not the name after the colon; `{app}` is the app's
    /// name ("Quit {app}").
    pub label: Option<&'static str>,
    /// The submenu it is in, which goes where its first item would.
    pub submenu: Option<&'static str>,
    /// What macOS knows it as (Edit's Undo, Copy, …), so text fields get it.
    pub os_action: Option<OsAction>,
}

pub struct Command {
    /// "Card: Duplicate": the part before the colon is its context.
    pub name: &'static str,
    pub when: When,
    pub action: fn() -> Box<dyn Action>,
    /// Its menu item, if it has one.
    pub menu: Option<MenuSpot>,
}

const fn command(name: &'static str, when: When, action: fn() -> Box<dyn Action>) -> Command {
    Command { name, when, action, menu: None }
}

impl Command {
    /// Puts the command in `menu`, at `order`.
    const fn menu(mut self, menu: MenuBar, order: u16) -> Command {
        self.menu = Some(MenuSpot { menu, order, separated: false, label: None, submenu: None, os_action: None });
        self
    }

    /// With a separator before its menu item.
    const fn separated(mut self) -> Command {
        if let Some(spot) = &mut self.menu {
            spot.separated = true;
        }
        self
    }

    /// In the submenu `name` of its menu.
    const fn submenu(mut self, name: &'static str) -> Command {
        if let Some(spot) = &mut self.menu {
            spot.submenu = Some(name);
        }
        self
    }

    /// macOS's `os_action` (Edit ▸ Copy, …).
    const fn os(mut self, os_action: OsAction) -> Command {
        if let Some(spot) = &mut self.menu {
            spot.os_action = Some(os_action);
        }
        self
    }

    /// Its menu item reads `label`, not the name after the colon.
    const fn label(mut self, label: &'static str) -> Command {
        if let Some(spot) = &mut self.menu {
            spot.label = Some(label);
        }
        self
    }

    /// What its menu item reads.
    pub fn menu_label(&self) -> String {
        match self.menu.and_then(|spot| spot.label) {
            Some(label) => label.replace("{app}", crate::APP_NAME),
            None => self.name.split_once(": ").map_or(self.name, |(_, name)| name).to_string(),
        }
    }
}

/// Every command, in the order the palette lists them before a query.
/// `.menu(File, 30)` puts one in a menu, `.separated()` after a separator,
/// `.label("…")` names its menu item otherwise.
pub static COMMANDS: &[Command] = &[
    // Set
    command("Set: Overview", When::Always, || Box::new(OpenSetOverview)).menu(Set, 10).label("Set Overview"),
    command("Set: New Card", When::Always, || Box::new(NewCard)).menu(File, 10),
    command("Set: Go to File or Card…", When::Always, || Box::new(GoToFile)).menu(File, 50),
    command("Set: New Print Run…", When::Always, || Box::new(NewPrintRun)).menu(PrintMenu, 10),
    command("Set: New Boosters…", When::Always, || Box::new(NewBoosters)).menu(PrintMenu, 20),
    command("Set: Open Print Run or Boosters", When::Always, || Box::new(OpenPrintRun)).menu(PrintMenu, 30),
    command("Set: Print…", When::Always, || Box::new(Print)).menu(PrintMenu, 40).separated(),
    command("Set: Export to Cockatrice", When::Always, || Box::new(ExportCockatrice)).menu(PrintMenu, 50).separated(),
    command("Set: Export Card Images", When::Always, || Box::new(ExportCardImages)).menu(PrintMenu, 60),
    command("Set: Renumber Cards by Colour", When::Always, || Box::new(RenumberCards)),
    command("Set: Fill Skeleton Gaps (Agent)", When::Always, || Box::new(FillSkeletonGaps)),
    command("Set: Generate Art for Cards Without Art…", When::Always, || Box::new(GenerateMissingArt))
        .menu(Set, 20)
        .separated(),
    command("Set: History…", When::Always, || Box::new(OpenHistory)).menu(Set, 50).separated(),
    command("Set: Archive…", When::Always, || Box::new(OpenArchive)).menu(Set, 60),
    command("Set: Copy Default Card Template into Set", When::Always, || Box::new(EjectTemplate))
        .menu(Set, 30)
        .separated(),
    command("Set: Switch Set…", When::Always, || Box::new(SwitchSet)).menu(File, 40),
    command("Set: Open Set Folder…", When::Always, || Box::new(OpenFolder)).menu(File, 30).separated(),
    command("Set: New Set…", When::Always, || Box::new(NewSet)).menu(File, 20),
    // The downloadable sample set (docs/sample-set.md)
    command("Set: Open Sample Set", When::Always, || Box::new(OpenSampleSet)).menu(File, 38),
    command("Set: New Set from Sample…", When::Always, || Box::new(NewSetFromSample)).menu(File, 22),
    command("Set: Reset Sample Set…", When::Always, || Box::new(ResetSampleSet)).menu(File, 39),
    command("Set: Rename Folders to card/ and card art/", When::LegacyFolders, || Box::new(RenameLegacyFolders))
        .menu(Set, 40),
    // GitHub (docs/github.md)
    command("GitHub: Open from GitHub…", When::Always, || Box::new(OpenFromGitHub)).menu(GitHub, 30).separated(),
    command("GitHub: Share on GitHub…", When::Always, || Box::new(ShareOnGitHub)).menu(GitHub, 40),
    command("GitHub: Invite People…", When::Always, || Box::new(InvitePeople)).menu(GitHub, 50),
    command("GitHub: Sync Now", When::Always, || Box::new(SyncNow)).menu(GitHub, 60).separated(),
    command("GitHub: Resolve Changes…", When::Always, || Box::new(ResolveChanges)).menu(GitHub, 70),
    command("GitHub: Sign In…", When::Always, || Box::new(SignInToGitHub)).menu(GitHub, 10),
    command("GitHub: Sign Out", When::Always, || Box::new(SignOutOfGitHub)).menu(GitHub, 20),
    // Filters
    command("View: Search Files and Cards", When::Always, || Box::new(FocusSearch)),
    command("View: Filters…", When::Always, || Box::new(OpenFilters)).menu(ViewMenu, 35).separated(),
    command("View: Clear Filters", When::Always, || Box::new(ClearFilters)).menu(ViewMenu, 36),
    // Card
    command("Card: Toggle Preview / TOML", When::Card, || Box::new(ToggleCardView)).menu(ViewMenu, 40).separated(),
    command("Card: Duplicate", When::Card, || Box::new(DuplicateCard)).menu(CardMenu, 10),
    command("Card: Rename File…", When::Card, || Box::new(RenameCard)).menu(CardMenu, 20),
    command("Card: Move to Archive", When::Card, || Box::new(ArchiveCard)).menu(CardMenu, 30),
    command("Card: Export as PNG", When::Card, || Box::new(ExportCardImage)).menu(CardMenu, 40),
    command("Card: Suggest Text for Missing Fields", When::Card, || Box::new(SuggestMissingFields))
        .menu(CardMenu, 100)
        .separated()
        .submenu("Suggest")
        .label("Text for Missing Fields"),
    command("Card: Suggest Name", When::Card, || Box::new(SuggestName))
        .menu(CardMenu, 101)
        .separated()
        .submenu("Suggest")
        .label("Name"),
    command("Card: Suggest Type Line", When::Card, || Box::new(SuggestTypeLine))
        .menu(CardMenu, 102)
        .submenu("Suggest")
        .label("Type Line"),
    command("Card: Suggest Rules Text", When::Card, || Box::new(SuggestRulesText))
        .menu(CardMenu, 103)
        .submenu("Suggest")
        .label("Rules Text"),
    command("Card: Suggest Flavor Text", When::Card, || Box::new(SuggestFlavorText))
        .menu(CardMenu, 104)
        .submenu("Suggest")
        .label("Flavor Text"),
    command("Card: Suggest Rarity", When::Card, || Box::new(SuggestRarity))
        .menu(CardMenu, 105)
        .submenu("Suggest")
        .label("Rarity"),
    command("Card: Suggest Mana Cost", When::Card, || Box::new(SuggestManaCost))
        .menu(CardMenu, 106)
        .submenu("Suggest")
        .label("Mana Cost"),
    command("Card: Suggest Power/Toughness", When::Card, || Box::new(SuggestPowerToughness))
        .menu(CardMenu, 107)
        .submenu("Suggest")
        .label("Power/Toughness"),
    command("Card: Suggest Loyalty", When::Card, || Box::new(SuggestLoyalty))
        .menu(CardMenu, 108)
        .submenu("Suggest")
        .label("Loyalty"),
    command("Card: Suggest Defense", When::Card, || Box::new(SuggestDefense))
        .menu(CardMenu, 109)
        .submenu("Suggest")
        .label("Defense"),
    command("Card: Generate Art", When::Card, || Box::new(GenerateCardArt)).menu(CardMenu, 80).separated(),
    command("Card: Add Art Version", When::Card, || Box::new(AddArtVersion)).menu(CardMenu, 90),
    // Agent
    command("Agent: Fix Lint Issues", When::Card, || Box::new(AgentFixLints)),
    command("Agent: Write Flavor Text", When::Card, || Box::new(AgentWriteFlavorText)),
    command("Agent: Suggest Art Prompt", When::Card, || Box::new(AgentSuggestArtPrompt)),
    command("Agent: Art Prompt + Art", When::Card, || Box::new(AgentArtPromptAndArt)),
    command("Agent: Balance Check", When::Card, || Box::new(AgentBalanceCheck)),
    command("Agent: Make a Variant", When::Card, || Box::new(AgentMakeVariant)),
    command("Agent: Focus Input", When::Always, || Box::new(FocusAgent)).menu(ViewMenu, 120).label("Focus Agent"),
    // View
    command("View: Command Palette…", When::MenuOnly, || Box::new(ToggleCommandPalette)).menu(ViewMenu, 10),
    command("View: Zoom In", When::Zoomable, || Box::new(ZoomIn)).menu(ViewMenu, 70),
    command("View: Zoom Out", When::Zoomable, || Box::new(ZoomOut)).menu(ViewMenu, 80),
    command("View: Actual Size", When::Zoomable, || Box::new(ResetZoom)).menu(ViewMenu, 90),
    command("View: Toggle Card Sidebar", When::Card, || Box::new(ToggleCardSidebar)).menu(ViewMenu, 50),
    command("View: Flip Card (front / back)", When::Card, || Box::new(FlipCard))
        .menu(CardMenu, 50)
        .separated()
        .label("Show Back / Front Side"),
    command("View: Rotate Card Clockwise", When::Card, || Box::new(RotateClockwise)).menu(CardMenu, 60),
    command("View: Rotate Card Counterclockwise", When::Card, || Box::new(RotateCounterclockwise)).menu(CardMenu, 70),
    command("View: Toggle Project Panel", When::Always, || Box::new(ToggleLeftDock)).menu(ViewMenu, 20).separated(),
    command("View: Focus Project Panel", When::Always, || Box::new(FocusProjectPanel)).menu(ViewMenu, 25),
    command("View: Toggle Agent Panel", When::Always, || Box::new(ToggleRightDock)).menu(ViewMenu, 30),
    command("View: Next Tab", When::Always, || Box::new(ActivateNextTab)).menu(ViewMenu, 100).separated(),
    command("View: Previous Tab", When::Always, || Box::new(ActivatePreviousTab)).menu(ViewMenu, 110),
    command("View: Close Tab", When::Always, || Box::new(CloseActiveTab)).menu(File, 140).separated(),
    // Tabs and panes (workspace/panes.rs)
    command("Tab: Close Others", When::Always, || Box::new(CloseOtherTabs)),
    command("Tab: Close Left", When::Always, || Box::new(CloseTabsToTheLeft)),
    command("Tab: Close Right", When::Always, || Box::new(CloseTabsToTheRight)),
    command("Tab: Close Clean", When::Always, || Box::new(CloseCleanTabs)),
    command("Tab: Close All", When::Always, || Box::new(CloseAllTabs)).menu(File, 150),
    command("Tab: Pin / Unpin", When::Always, || Box::new(TogglePinTab)),
    command("Tab: Toggle Read-Only", When::Card, || Box::new(ToggleReadOnlyTab)),
    command("Tab: Move to Next Pane", When::Always, || Box::new(MoveTabToNextPane))
        .menu(ViewMenu, 136)
        .submenu("Editor Layout")
        .separated()
        .label("Move Tab to Next Pane"),
    command("Pane: Split Up", When::Always, || Box::new(SplitUp))
        .menu(ViewMenu, 130)
        .separated()
        .submenu("Editor Layout"),
    command("Pane: Split Down", When::Always, || Box::new(SplitDown)).menu(ViewMenu, 131).submenu("Editor Layout"),
    command("Pane: Split Left", When::Always, || Box::new(SplitLeft)).menu(ViewMenu, 132).submenu("Editor Layout"),
    command("Pane: Split Right", When::Always, || Box::new(SplitRight)).menu(ViewMenu, 133).submenu("Editor Layout"),
    command("Pane: Close Pane", When::Always, || Box::new(ClosePane)).menu(ViewMenu, 135).submenu("Editor Layout"),
    command("Pane: Close All Tabs and Panes", When::Always, || Box::new(CloseAllTabsAndPanes)),
    command("Pane: Focus Left", When::Always, || Box::new(ActivatePaneLeft)),
    command("Pane: Focus Right", When::Always, || Box::new(ActivatePaneRight)),
    command("Pane: Focus Up", When::Always, || Box::new(ActivatePaneUp)),
    command("Pane: Focus Down", When::Always, || Box::new(ActivatePaneDown)),
    command("View: Toggle Layout Overlay", When::Card, || Box::new(ToggleLayoutOverlay)),
    // App
    command("App: Settings", When::Always, || Box::new(OpenSettings)).menu(AppMenu, 10).label("Settings…"),
    command("App: Quit", When::Always, || Box::new(Quit)).menu(AppMenu, 20).separated().label("Quit {app}"),
    // Edit: the text fields' own actions, so menu-only.
    command("Edit: Undo", When::MenuOnly, || Box::new(input::Undo)).menu(Edit, 10).os(OsAction::Undo),
    command("Edit: Redo", When::MenuOnly, || Box::new(input::Redo)).menu(Edit, 20).os(OsAction::Redo),
    command("Edit: Cut", When::MenuOnly, || Box::new(input::Cut)).menu(Edit, 30).separated().os(OsAction::Cut),
    command("Edit: Copy", When::MenuOnly, || Box::new(input::Copy)).menu(Edit, 40).os(OsAction::Copy),
    command("Edit: Paste", When::MenuOnly, || Box::new(input::Paste)).menu(Edit, 50).os(OsAction::Paste),
    command("Edit: Select All", When::MenuOnly, || Box::new(input::SelectAll)).menu(Edit, 60).os(OsAction::SelectAll),
    // Window (workspace/window_menu.rs)
    command("Window: Minimize", When::Always, || Box::new(MinimizeWindow)).menu(Window, 10),
    command("Window: Zoom", When::Always, || Box::new(ZoomWindow)).menu(Window, 20),
    command("Window: Bring All to Front", When::Always, || Box::new(BringAllToFront)).menu(Window, 30).separated(),
    // Help
    command("Help: Documentation", When::Always, || Box::new(OpenDocs)).menu(Help, 10).label("{app} Help"),
    command("Help: Keyboard Shortcuts", When::Always, || Box::new(OpenShortcutsDoc)).menu(Help, 20),
];

/// The keys bound to `action`, as the menus show them ("⌘⇧P"); the
/// first binding when there are several.
pub fn keys_for(action: &dyn Action, cx: &App) -> String {
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    keymap
        .bindings_for_action(action)
        .next()
        .map(|binding| binding.keystrokes().iter().map(|keys| keys.to_string()).collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

/// How many recent commands are remembered.
const HISTORY_LEN: usize = 12;

/// The commands run lately, most recent first, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    #[serde(default)]
    pub recent: Vec<String>,
}

fn history_file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MTG_COMMAND_HISTORY_FILE") {
        return Some(PathBuf::from(path));
    }
    Some(crate::recent::file()?.with_file_name("commands.toml"))
}

impl History {
    pub fn load() -> History {
        history_file()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Puts `name` first.
    pub fn touch(&mut self, name: &str) {
        self.recent.retain(|recent| recent != name);
        self.recent.insert(0, name.to_string());
        self.recent.truncate(HISTORY_LEN);
    }

    /// How recently `name` ran: `HISTORY_LEN` for the last command, down
    /// to 1; 0 if not lately.
    pub fn recency(&self, name: &str) -> usize {
        self.recent.iter().position(|recent| recent == name).map_or(0, |ix| HISTORY_LEN - ix)
    }

    pub fn save(&self) {
        let Some(path) = history_file() else { return };
        let written = toml::to_string(self).map_err(std::io::Error::other).and_then(|text| {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            card::project::atomic_write(&path, &text)
        });
        if let Err(err) = written {
            eprintln!("couldn't write {}: {err}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{COMMANDS, HISTORY_LEN, History};

    #[test]
    fn names_are_unique_and_have_a_context() {
        let mut seen = std::collections::HashSet::new();
        for command in COMMANDS {
            assert!(seen.insert(command.name), "{} twice", command.name);
            let (context, name) = command.name.split_once(": ").expect(command.name);
            assert!(!context.is_empty() && !name.is_empty());
        }
    }

    #[test]
    fn history_keeps_the_latest_first() {
        let mut history = History::default();
        for name in ["A", "B", "A", "C"] {
            history.touch(name);
        }
        assert_eq!(history.recent, ["C", "A", "B"]);
        assert!(history.recency("C") > history.recency("A"));
        assert_eq!(history.recency("Z"), 0);
        for ix in 0..20 {
            history.touch(&ix.to_string());
        }
        assert_eq!(history.recent.len(), HISTORY_LEN);
    }
}
