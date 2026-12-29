//! Every command of the app in one table, [`COMMANDS`]: the command
//! palette (`⌘⇧P`, [`crate::palette`]) lists it, each with the keys the
//! keymap gives its action (`workspace::bind_keys`), so a command needs no
//! shortcut written here. A new command is one line: its name as
//! "Context: Name", when it applies ([`When`]) and the action it
//! dispatches (any GPUI action the workspace handles), and, for a menu
//! item, where it goes in the menu bar ([`Command::menu`]; the menus are
//! built from this table in [`crate::menus`]).
//!
//! Menus follow the window ([`MenuState`]): `.shown_if(…)` hides an item
//! whose alternative applies instead (Sign In… / Sign Out, Share on
//! GitHub… / Open on GitHub) or whose subject isn't there (Resolve
//! Changes… without conflicts), `.enabled_if(…)` grays out one that
//! doesn't apply to what is open (Show Back Side on a single-faced card),
//! and an item whose [`When`] doesn't apply is grayed out too. The Card
//! menu only shows while a card tab is active ([`MenuBar::context`]).
//!
//! Recently run commands float to the top of the palette ([`History`],
//! kept beside the recent sets).

use gpui_kit::*;

use card::fresh::FreshField;

use crate::draft_view::EventCommand;
use crate::workspace::*;
use MenuBar::{
    App as AppMenu, Card as CardMenu, Decks as DecksMenu, Edit, File, GitHub, Help, Limited as LimitedMenu,
    Play as PlayMenu, Print as PrintMenu, Set, View as ViewMenu, Window,
};
use gpui_kit::component::input;
pub use when::{Scope, When};

mod history;
mod when;
pub use history::History;

/// Which windows have a command: a set's editor, Play Mode's Constructed
/// (the same workspace on the Play library), or both; or Limited alone.
/// Whether Limited has one of the others' too is said apart
/// ([`Command::limited`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Set,
    Constructed,
    Both,
    Limited,
}

/// What the active card tab's card allows, as its sidebar decides
/// (`card_tab::sidebar`): the Card menu grays out the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CardFacts {
    /// A double-faced card: Show Back / Front Side.
    pub has_back: bool,
    /// The preview shows the back.
    pub shows_back: bool,
    /// Both sides fit the preview (`card_tab::sides`).
    pub both_fit: bool,
    /// The preview shows both sides.
    pub shows_both: bool,
    /// Suggest ▸ Text for Missing Fields has something to fill.
    pub missing_fields: bool,
    /// Which Suggest ▸ fields the sidebar's face can have, in
    /// [`FreshField::ALL`] order.
    pub fresh: [bool; FreshField::ALL.len()],
    /// The card is flagged for review: Clear Flag.
    pub flagged: bool,
}

impl CardFacts {
    /// What the card tab's sidebar allows for `card` on face `face`.
    pub fn of(card: Option<&card::Card>, face: usize, has_back: bool, shows_back: bool) -> CardFacts {
        let fresh = FreshField::ALL.map(|field| card.is_some_and(|card| field.state(card, face).is_ok()));
        let missing_fields = card.is_some_and(|card| !card::missing::missing_fields(card).is_empty());
        let flagged = card.is_some_and(card::Card::is_flagged);
        CardFacts { has_back, shows_back, both_fit: false, shows_both: false, missing_fields, fresh, flagged }
    }

    /// What Flip shows next: both sides → the front alone → the back
    /// alone → both, when both fit; else the other side.
    pub fn flip_label(&self) -> &'static str {
        match (self.both_fit, self.shows_both, self.shows_back) {
            (true, true, _) => "Front Side Only",
            (true, false, true) => "Both Sides",
            (false, _, true) => "Front Side",
            (_, _, false) => "Back Side",
        }
    }

    pub fn suggests(&self, field: FreshField) -> bool {
        FreshField::ALL.iter().position(|of| *of == field).is_some_and(|ix| self.fresh[ix])
    }
}

/// What the menus know of the window: which items show
/// ([`Command::shown_if`]) and which are enabled ([`Command::enabled_if`]).
/// The menu bar is built again when it changes ([`crate::menus::update`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuState {
    /// An independent simulator window, and whether it's in full screen.
    pub draft_fullscreen: Option<bool>,
    /// Constructed, and whether its window (Play Mode's) is in full screen.
    pub constructed: Option<bool>,
    /// Limited, and whether its window (Play Mode's) is in full screen.
    pub limited: Option<bool>,
    pub scope: Scope,
    /// The active card tab's card, when `scope.card`; a deck's flag.
    pub card: CardFacts,
    /// Signed in to GitHub: the username ("" until it is looked up).
    pub github_user: Option<String>,
    /// The repository the set syncs with, when shared.
    pub remote: Option<String>,
    /// The set is a GitHub copy that doesn't sync yet (Turn On Syncing…).
    pub github_copy: bool,
    /// A merge waits for a person (Resolve Changes…).
    pub conflicts: bool,
    /// The open set is a real Magic set, which can't be shared.
    pub magic_set: bool,
    /// The set has print runs or booster files.
    pub has_runs: bool,
    /// A downloaded copy of the sample set exists (Reset Sample Set…).
    pub sample_copy: bool,
    /// The active tab is a page of the set's lore (`docs/lore.md`).
    pub lore_page: bool,
    /// The window's zoom in percent (`crate::zoom`; 0 before it is known).
    pub zoom: u32,
    /// The app updates itself (Help ▸ Check for Updates…; `crate::updates`).
    pub updates: bool,
    /// The set's language in English ("Swedish") when it isn't English:
    /// View ▸ Show Card Names in English, or in it ([`crate::card_names`]).
    pub language: Option<String>,
    /// Cards are listed by their English names ([`crate::card_names::in_english`]).
    pub names_in_english: bool,
    /// What of the AI is off ([`crate::ai_gate`]): the commands that need
    /// it are grayed out, and marked in the palette.
    pub ai_off: crate::ai_gate::AiOff,
}

impl MenuState {
    /// Which workspace the window is.
    pub fn kind(&self) -> WorkspaceKind {
        match (self.constructed, self.limited) {
            (Some(_), _) => WorkspaceKind::Constructed,
            (None, Some(_)) => WorkspaceKind::Limited,
            (None, None) => WorkspaceKind::Set,
        }
    }

    pub fn signed_in(&self) -> bool {
        self.github_user.is_some()
    }

    pub fn shared(&self) -> bool {
        self.remote.is_some()
    }

    /// The set's page on GitHub, when it syncs with a repository there.
    pub fn github_page(&self) -> Option<String> {
        let (owner, name) = sync::setup::github_slug(self.remote.as_deref()?)?;
        Some(format!("https://github.com/{owner}/{name}"))
    }
}

/// A rule of [`Command::shown_if`] or [`Command::enabled_if`].
pub type Rule = fn(&MenuState) -> bool;

/// The menus of the menu bar, in its order; one with no items isn't
/// shown. `App` is the application menu (macOS's first).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MenuBar {
    App,
    File,
    Edit,
    View,
    /// Constructed's collections and decks (`workspace/constructed/`).
    Decks,
    /// Limited's sets, where Constructed has Decks (`workspace/limited/`).
    Limited,
    Card,
    Set,
    Print,
    GitHub,
    /// Play Mode's window, plain or in a mode (`workspace/drafts.rs`).
    Play,
    Window,
    Help,
}

impl MenuBar {
    pub const ALL: [MenuBar; 13] = [
        MenuBar::App,
        MenuBar::File,
        MenuBar::Edit,
        MenuBar::View,
        MenuBar::Decks,
        MenuBar::Limited,
        MenuBar::Card,
        MenuBar::Set,
        MenuBar::Print,
        MenuBar::GitHub,
        MenuBar::Play,
        MenuBar::Window,
        MenuBar::Help,
    ];

    /// A context menu: shown only while what it acts on is active (Card,
    /// with a card tab), as Mac apps do.
    pub fn context(self, state: &MenuState) -> bool {
        match self {
            MenuBar::Card => state.scope.card,
            _ => true,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            // macOS titles it with the bundle's CFBundleName whatever it's
            // given: the short name, "Card Set Creator (Dev)" in a dev build.
            MenuBar::App => crate::build_info::current().display_name(),
            MenuBar::File => "File",
            MenuBar::Edit => "Edit",
            MenuBar::View => "View",
            MenuBar::Decks => "Decks",
            MenuBar::Limited => "Limited",
            MenuBar::Card => "Card",
            MenuBar::Set => "Set",
            MenuBar::Print => "Print",
            MenuBar::GitHub => "GitHub",
            MenuBar::Play => "Play Mode",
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
    /// name ("Quit {app}"), `{user}` the GitHub user, `{side}` the side a
    /// flip shows ("Back" or "Front"), `{language}` the set's language
    /// ("Swedish").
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
    /// The windows that have it: a set's editor unless it says otherwise,
    /// so a new command of a set's never shows in Constructed.
    pub place: Place,
    /// Whether Limited has it: only what says so, so that no command of a
    /// set's or a deck's shows there.
    pub limited: bool,
    pub action: fn() -> Box<dyn Action>,
    /// Its menu item, if it has one.
    pub menu: Option<MenuSpot>,
    /// When it is in the menus and the palette at all.
    pub shown: Rule,
    /// When it can run: grayed out in the menus otherwise, and left out of
    /// the palette.
    pub enabled: Rule,
    /// The AI it needs: without it, grayed out in the menus and marked
    /// "(needs AI)" in the palette, which opens Set Up AI instead.
    pub needs: Option<crate::ai_gate::Need>,
}

fn always(_: &MenuState) -> bool {
    true
}

const fn command(name: &'static str, when: When, action: fn() -> Box<dyn Action>) -> Command {
    Command {
        name,
        when,
        place: Place::Set,
        limited: false,
        action,
        menu: None,
        shown: always,
        enabled: always,
        needs: None,
    }
}

impl Command {
    /// In a set's editor and in Constructed.
    const fn both(mut self) -> Command {
        self.place = Place::Both;
        self
    }

    /// In every workspace: a set's editor, Constructed and Limited.
    const fn everywhere(self) -> Command {
        self.both().and_limited()
    }

    /// In Limited too.
    const fn and_limited(mut self) -> Command {
        self.limited = true;
        self
    }

    /// In Constructed only.
    const fn constructed(mut self) -> Command {
        self.place = Place::Constructed;
        self
    }

    /// In Limited only.
    const fn only_limited(mut self) -> Command {
        self.place = Place::Limited;
        self.and_limited()
    }

    /// Whether the window `state` is of has it.
    fn here(&self, state: &MenuState) -> bool {
        match state.kind() {
            WorkspaceKind::Set => matches!(self.place, Place::Set | Place::Both),
            WorkspaceKind::Constructed => matches!(self.place, Place::Constructed | Place::Both),
            WorkspaceKind::Limited => self.limited,
        }
    }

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

    /// Shown only when `rule` holds: for an item with an alternative that
    /// shows instead, or about something the set doesn't have.
    const fn shown_if(mut self, rule: Rule) -> Command {
        self.shown = rule;
        self
    }

    /// Enabled only when `rule` holds: for an item that applies here but
    /// not to what is open now.
    const fn enabled_if(mut self, rule: Rule) -> Command {
        self.enabled = rule;
        self
    }

    /// Needs the text AI.
    const fn needs_ai(mut self) -> Command {
        self.needs = Some(crate::ai_gate::Need::Text);
        self
    }

    /// Needs image generation.
    const fn needs_images(mut self) -> Command {
        self.needs = Some(crate::ai_gate::Need::Image);
        self
    }

    /// Needs both (Art Prompt + Art).
    const fn needs_both(mut self) -> Command {
        self.needs = Some(crate::ai_gate::Need::Both);
        self
    }

    /// Its hint when the AI it needs is off ([`crate::ai_gate::AiOff::hint`]).
    pub fn ai_hint(&self, state: &MenuState) -> Option<&'static str> {
        self.needs.and_then(|need| state.ai_off.hint(need))
    }

    /// What the palette lists it as: its name, with "(needs AI)" when the
    /// AI it needs is off.
    pub fn palette_label(&self, state: &MenuState) -> String {
        let suffix = if self.ai_hint(state).is_some() { crate::ai_gate::PALETTE_SUFFIX } else { "" };
        format!("{}{suffix}", self.name)
    }

    /// Whether the palette offers it.
    pub fn applies(&self, state: &MenuState) -> bool {
        self.here(state) && self.when.applies(state.scope) && (self.shown)(state) && (self.enabled)(state)
    }

    /// Its menu item: `None` hidden, else whether it is enabled. A
    /// menu-only item ([`When::MenuOnly`]) is always enabled.
    pub fn menu_item_state(&self, state: &MenuState) -> Option<bool> {
        if !self.here(state) || !(self.shown)(state) {
            return None;
        }
        let applies = self.when == When::MenuOnly || self.when.applies(state.scope);
        Some(applies && (self.enabled)(state) && self.ai_hint(state).is_none())
    }

    /// What its menu item reads.
    pub fn menu_label(&self, state: &MenuState) -> String {
        let suffix = if self.ai_hint(state).is_some() { crate::ai_gate::PALETTE_SUFFIX } else { "" };
        format!("{}{suffix}", self.plain_menu_label(state))
    }

    fn plain_menu_label(&self, state: &MenuState) -> String {
        match self.menu.and_then(|spot| spot.label) {
            Some(label) => {
                let user = state.github_user.as_deref().unwrap_or_default();
                let label =
                    if user.is_empty() { label.replace(" ({user})", "") } else { label.replace("{user}", user) };
                let zoom = match state.zoom {
                    0 | 100 => String::new(),
                    zoom => format!(" ({zoom}%)"),
                };
                label
                    .replace(" ({zoom})", &zoom)
                    .replace("{app}", crate::build_info::current().full_name())
                    .replace(
                        "{fullscreen}",
                        if state.constructed.or(state.limited) == Some(true) {
                            "Exit Full Screen"
                        } else {
                            "Enter Full Screen"
                        },
                    )
                    .replace("{side}", state.card.flip_label())
                    .replace("{language}", state.language.as_deref().unwrap_or("the Set's Language"))
            }
            None => self.name.split_once(": ").map_or(self.name, |(_, name)| name).to_string(),
        }
    }
}

/// Every command, in the order the palette lists them before a query.
/// `.menu(File, 30)` puts one in a menu, `.separated()` after a separator,
/// `.label("…")` names its menu item otherwise.
pub static COMMANDS: &[Command] = &[
    // Set
    command("Set: Overview", When::Always, || Box::new(OpenSetOverview))
        .menu(Set, 10)
        .separated()
        .label("Set Overview"),
    command("Set: Edit Goals", When::Always, || Box::new(EditGoals)).menu(Set, 11),
    command("Set: New Card", When::Always, || Box::new(NewCard)).menu(Set, 5),
    command("File: Go to File…", When::Always, || Box::new(GoToFile)).menu(File, 50).everywhere(),
    // Magic Set Editor (docs/mse.md)
    command("File: Import Magic Set Editor Set (.mse-set)…", When::Always, || Box::new(ImportMse))
        .menu(File, 60)
        .separated()
        .submenu("Import")
        .label("Magic Set Editor Set (.mse-set)…"),
    command("File: Export Magic Set Editor Set (.mse-set)…", When::Always, || Box::new(ExportMse))
        .menu(File, 70)
        .submenu("Export")
        .label("Magic Set Editor Set (.mse-set)…"),
    command("Set: New Print Run…", When::Always, || Box::new(NewPrintRun)).menu(PrintMenu, 10),
    command("Set: New Boosters…", When::Always, || Box::new(NewBoosters)).menu(PrintMenu, 20),
    command("Set: Open Print Run or Boosters", When::Always, || Box::new(OpenPrintRun))
        .menu(PrintMenu, 30)
        .enabled_if(|s| s.has_runs),
    command("Set: Export to Cockatrice", When::Always, || Box::new(ExportCockatrice)).menu(PrintMenu, 50).separated(),
    command("Set: Export Card Images", When::Always, || Box::new(ExportCardImages)).menu(PrintMenu, 60),
    // Lore (docs/lore.md)
    command("Set: New Lore Page…", When::Always, || Box::new(NewLorePage)).menu(Set, 12).separated(),
    command("Set: New Creature Type…", When::Always, || Box::new(NewCreatureType)).menu(Set, 13),
    command("Set: Draft the Set's Lore from Its Cards (Agent)", When::Always, || Box::new(DraftLore))
        .menu(Set, 14)
        .label("Draft Lore from the Cards (Agent)")
        .needs_ai(),
    command("Lore: Expand This Page (Agent)", When::Always, || Box::new(AgentExpandLorePage))
        .enabled_if(|s| s.lore_page)
        .needs_ai(),
    command("Lore: Suggest Related Characters and Places (Agent)", When::Always, || Box::new(AgentSuggestRelatedLore))
        .enabled_if(|s| s.lore_page)
        .needs_ai(),
    command("Lore: Check Consistency with the Cards (Agent)", When::Always, || Box::new(AgentCheckLoreConsistency))
        .enabled_if(|s| s.lore_page)
        .needs_ai(),
    command("Lore: Always Read by the Agent (Toggle)", When::Always, || Box::new(ToggleLoreAlwaysForAgent))
        .enabled_if(|s| s.lore_page),
    command("Lore: Add Creature Types to Pages…", When::Always, || Box::new(AddCreatureTypesToLore)),
    command("Set: Fill Skeleton Gaps (Agent)", When::Always, || Box::new(FillSkeletonGaps)).needs_ai(),
    command("Set: Generate Art for Cards Without Art…", When::Always, || Box::new(GenerateMissingArt))
        .menu(Set, 20)
        .submenu("Art")
        .needs_images(),
    command("Set: History…", When::Always, || Box::new(OpenHistory)).menu(Set, 50).separated(),
    command("Set: Archive…", When::Always, || Box::new(OpenArchive)).menu(Set, 60),
    command("Set: Copy Default Card Template into Set", When::Always, || Box::new(EjectTemplate))
        .menu(Set, 30)
        .separated(),
    // Art styles (docs/art-styles.md)
    command("Set: Create New Art Style…", When::Always, || Box::new(OpenArtStyles)).menu(Set, 18).separated(),
    command("Set: Draw All Art in a Style…", When::Always, || Box::new(DrawAllArtInStyle))
        .menu(Set, 24)
        .submenu("Art")
        .needs_images(),
    command("Set: Write an Art Style from the Lore (Agent)", When::Always, || Box::new(WriteArtStyleFromLore))
        .menu(Set, 19)
        .submenu("Art")
        .label("Write an Art Style from the Lore (Agent)")
        .needs_ai(),
    command("Set: Copy Default Art Styles into Set", When::Always, || Box::new(CopyDefaultArtStyles)).menu(Set, 32),
    // Keywords (docs/keywords.md)
    command("Set: Keywords…", When::Always, || Box::new(OpenKeywords)).menu(Set, 25).separated(),
    command("Set: New Keyword…", When::Always, || Box::new(NewKeyword)).menu(Set, 26),
    command("Set: New Card Type…", When::Always, || Box::new(NewCardType)).menu(Set, 27),
    command("Keyword: Rename…", When::Always, || Box::new(RenameKeyword)),
    command("Set: Switch Set…", When::Always, || Box::new(SwitchSet)).menu(File, 40),
    command("Set: Open Set Folder…", When::Always, || Box::new(OpenFolder)).menu(File, 30).separated(),
    command("Set: New Set…", When::Always, || Box::new(NewSet)).menu(File, 20),
    // The downloadable sample set (docs/sample-set.md)
    command("Set: Open Sample Set", When::Always, || Box::new(OpenSampleSet)).menu(File, 38),
    command("File: Add Magic Set…", When::Always, || Box::new(AddMagicSet)).menu(File, 21).both(),
    command("Set: New Set from Sample…", When::Always, || Box::new(NewSetFromSample)).menu(File, 22),
    command("Set: Duplicate Set…", When::Always, || Box::new(DuplicateSet)).menu(File, 24),
    command("Set: Reset Sample Set…", When::Always, || Box::new(ResetSampleSet))
        .menu(File, 39)
        .shown_if(|s| s.sample_copy),
    command("Set: Rename Folders to card/ and card art/", When::LegacyFolders, || Box::new(RenameLegacyFolders))
        .menu(Set, 40)
        .shown_if(|s| s.scope.legacy_folders),
    // GitHub (docs/github.md)
    command("GitHub: Open from GitHub…", When::Always, || Box::new(OpenFromGitHub)).menu(GitHub, 30).separated().both(),
    command("GitHub: Share on GitHub…", When::Always, || Box::new(ShareOnGitHub))
        .menu(GitHub, 40)
        .enabled_if(|s| !s.magic_set)
        .shown_if(|s| !s.shared() && !s.github_copy)
        .both(),
    command("GitHub: Turn On Syncing…", When::Always, || Box::new(TurnOnSyncing))
        .menu(GitHub, 42)
        .shown_if(|s| s.github_copy)
        .both(),
    command("GitHub: Open on GitHub", When::Always, || Box::new(OpenOnGitHub))
        .menu(GitHub, 41)
        .shown_if(|s| s.github_page().is_some())
        .both(),
    command("GitHub: Invite People…", When::Always, || Box::new(InvitePeople))
        .menu(GitHub, 50)
        .shown_if(|s| s.github_page().is_some())
        .both(),
    command("GitHub: Sync Now", When::Always, || Box::new(SyncNow))
        .menu(GitHub, 60)
        .separated()
        .shown_if(|s| s.shared())
        .both(),
    // The last resort for a waiting conflict (docs/github.md, "Force Sync").
    command("GitHub: Force Sync…", When::Always, || Box::new(ForceSync))
        .menu(GitHub, 61)
        .shown_if(|s| s.shared())
        .enabled_if(|s| s.conflicts)
        .both(),
    command("GitHub: Update README", When::Always, || Box::new(UpdateReadme))
        .menu(GitHub, 65)
        .shown_if(|s| s.shared())
        .both(),
    // Beside Sync Now for whoever checks the set's git by hand (docs/github.md).
    command("Set: Show Set Folder", When::Always, || Box::new(RevealSetFolder))
        .menu(GitHub, 80)
        .separated()
        .label(crate::workspace::REVEAL_LABEL),
    command("Set: Copy Set Folder Path", When::Always, || Box::new(CopySetFolderPath)).menu(GitHub, 81),
    command("GitHub: Resolve Changes…", When::Always, || Box::new(ResolveChanges))
        .menu(GitHub, 70)
        .shown_if(|s| s.conflicts)
        .both(),
    command("GitHub: Sign In…", When::Always, || Box::new(SignInToGitHub))
        .menu(GitHub, 10)
        .shown_if(|s| !s.signed_in())
        .both(),
    command("GitHub: Sign Out", When::Always, || Box::new(SignOutOfGitHub))
        .menu(GitHub, 20)
        .label("Sign Out ({user})")
        .shown_if(|s| s.signed_in())
        .both(),
    // Filters
    command("View: Search Files and Cards", When::Always, || Box::new(FocusSearch)).everywhere(),
    command("View: Filters…", When::Always, || Box::new(OpenFilters))
        .menu(ViewMenu, 37)
        .separated()
        .enabled_if(|s| s.kind() == WorkspaceKind::Set || s.scope.collection)
        .both(),
    command("View: Clear Filters", When::Always, || Box::new(ClearFilters)).menu(ViewMenu, 38),
    // Card
    command("Card: Toggle Preview / TOML", When::Views, || Box::new(ToggleCardView))
        .menu(ViewMenu, 45)
        .separated()
        .both(),
    command("Card: Duplicate", When::Card, || Box::new(DuplicateCard)).menu(CardMenu, 10),
    command("Card: Rename File…", When::Card, || Box::new(RenameCard)).menu(CardMenu, 20),
    command("Card: Move to Archive", When::Card, || Box::new(ArchiveCard)).menu(CardMenu, 30),
    command("Card: Export as PNG", When::Card, || Box::new(ExportCardImage)).menu(CardMenu, 40),
    command("Card: Flag for Review…", When::Card, || Box::new(FlagForReview)).menu(CardMenu, 45).separated(),
    command("Card: Clear Flag", When::Card, || Box::new(ClearFlag)).menu(CardMenu, 46).enabled_if(|s| s.card.flagged),
    command("View: Show Flagged Cards", When::Always, || Box::new(ShowFlaggedCards)).menu(ViewMenu, 39),
    // Card names in a set in another language (docs/languages.md): one of
    // the two shows, none for a set in English.
    command("View: Show Card Names in English", When::Always, || Box::new(ToggleCardNames))
        .menu(ViewMenu, 40)
        .shown_if(|s| s.language.is_some() && !s.names_in_english),
    command("View: Show Card Names in the Set's Language", When::Always, || Box::new(ToggleCardNames))
        .menu(ViewMenu, 41)
        .label("Show Card Names in {language}")
        .shown_if(|s| s.language.is_some() && s.names_in_english),
    command("View: Cards Overview", When::Always, || Box::new(OpenCards)).menu(ViewMenu, 31).separated(),
    command("View: Creature Overview", When::Always, || Box::new(OpenCreatures)).menu(ViewMenu, 32),
    command("View: Mana Cost Overview", When::Always, || Box::new(OpenManaCosts)).menu(ViewMenu, 33),
    command("View: Issues", When::Always, || Box::new(OpenIssues)).menu(ViewMenu, 34),
    command("View: Set News", When::Always, || Box::new(OpenNews)).menu(ViewMenu, 35),
    command("Agent: Review Flagged Cards", When::Always, || Box::new(ReviewFlaggedCards)).needs_ai(),
    command("Card: Suggest Text for Missing Fields", When::Card, || Box::new(SuggestMissingFields))
        .menu(CardMenu, 100)
        .separated()
        .submenu("Suggest")
        .label("Text for Missing Fields")
        .enabled_if(|s| s.card.missing_fields)
        .needs_ai(),
    command("Card: Suggest Name", When::Card, || Box::new(SuggestName))
        .menu(CardMenu, 101)
        .separated()
        .submenu("Suggest")
        .label("Name")
        .enabled_if(|s| s.card.suggests(FreshField::Name))
        .needs_ai(),
    command("Card: Suggest Type Line", When::Card, || Box::new(SuggestTypeLine))
        .menu(CardMenu, 102)
        .submenu("Suggest")
        .label("Type Line")
        .enabled_if(|s| s.card.suggests(FreshField::TypeLine))
        .needs_ai(),
    command("Card: Suggest Rules Text", When::Card, || Box::new(SuggestRulesText))
        .menu(CardMenu, 103)
        .submenu("Suggest")
        .label("Rules Text")
        .enabled_if(|s| s.card.suggests(FreshField::RulesText))
        .needs_ai(),
    command("Card: Suggest Flavor Text", When::Card, || Box::new(SuggestFlavorText))
        .menu(CardMenu, 104)
        .submenu("Suggest")
        .label("Flavor Text")
        .enabled_if(|s| s.card.suggests(FreshField::FlavorText))
        .needs_ai(),
    command("Card: Suggest Rarity", When::Card, || Box::new(SuggestRarity))
        .menu(CardMenu, 105)
        .submenu("Suggest")
        .label("Rarity")
        .enabled_if(|s| s.card.suggests(FreshField::Rarity))
        .needs_ai(),
    command("Card: Suggest Mana Cost", When::Card, || Box::new(SuggestManaCost))
        .menu(CardMenu, 106)
        .submenu("Suggest")
        .label("Mana Cost")
        .enabled_if(|s| s.card.suggests(FreshField::ManaCost))
        .needs_ai(),
    command("Card: Suggest Power/Toughness", When::Card, || Box::new(SuggestPowerToughness))
        .menu(CardMenu, 107)
        .submenu("Suggest")
        .label("Power/Toughness")
        .enabled_if(|s| s.card.suggests(FreshField::PowerToughness))
        .needs_ai(),
    command("Card: Suggest Loyalty", When::Card, || Box::new(SuggestLoyalty))
        .menu(CardMenu, 108)
        .submenu("Suggest")
        .label("Loyalty")
        .enabled_if(|s| s.card.suggests(FreshField::Loyalty))
        .needs_ai(),
    command("Card: Suggest Defense", When::Card, || Box::new(SuggestDefense))
        .menu(CardMenu, 109)
        .submenu("Suggest")
        .label("Defense")
        .enabled_if(|s| s.card.suggests(FreshField::Defense))
        .needs_ai(),
    command("Card: Suggest Counter", When::Card, || Box::new(SuggestCounter))
        .menu(CardMenu, 110)
        .submenu("Suggest")
        .label("Counter")
        .enabled_if(|s| s.card.suggests(FreshField::Counter))
        .needs_ai(),
    command("Card: Balance Check", When::Card, || Box::new(AgentBalanceCheck))
        .menu(CardMenu, 120)
        .separated()
        .needs_ai(),
    command("Card: Generate Art", When::Card, || Box::new(GenerateCardArt))
        .menu(CardMenu, 80)
        .separated()
        .needs_images(),
    command("Card: Add Art Version", When::Card, || Box::new(AddArtVersion)).menu(CardMenu, 90),
    // Agent
    command("Agent: Fix Lint Issues", When::Card, || Box::new(AgentFixLints)).needs_ai(),
    command("Agent: Write Flavor Text", When::Card, || Box::new(AgentWriteFlavorText)).needs_ai(),
    command("Agent: Suggest Art Prompt", When::Card, || Box::new(AgentSuggestArtPrompt)).needs_ai(),
    command("Agent: Art Prompt + Art", When::Card, || Box::new(AgentArtPromptAndArt)).needs_both(),
    command("Agent: Make a Variant", When::Card, || Box::new(AgentMakeVariant)).needs_ai(),
    command("Agent: Write Flavor Text from the Lore", When::Card, || Box::new(AgentLoreFlavorText)).needs_ai(),
    command("Agent: Link Card to Lore", When::Card, || Box::new(AgentLinkToLore)).needs_ai(),
    command("Agent: Focus Input", When::Always, || Box::new(FocusAgent))
        .menu(ViewMenu, 120)
        .label("Focus Agent")
        .everywhere(),
    // View
    command("View: Command Palette…", When::MenuOnly, || Box::new(ToggleCommandPalette))
        .menu(ViewMenu, 10)
        .everywhere(),
    command("View: Zoom In", When::Always, || Box::new(ZoomIn)).menu(ViewMenu, 70).everywhere(),
    command("View: Zoom Out", When::Always, || Box::new(ZoomOut)).menu(ViewMenu, 80).everywhere(),
    command("View: Actual Size", When::Always, || Box::new(ResetZoom))
        .menu(ViewMenu, 90)
        .label("Actual Size ({zoom})")
        .everywhere(),
    command("View: Toggle Card Sidebar", When::Sidebar, || Box::new(ToggleCardSidebar)).menu(ViewMenu, 50).everywhere(),
    command("View: Flip Card (front / back)", When::Card, || Box::new(FlipCard))
        .menu(CardMenu, 50)
        .separated()
        .label("Show {side}")
        .enabled_if(|s| s.card.has_back),
    command("View: Rotate Card Clockwise", When::Card, || Box::new(RotateClockwise)).menu(CardMenu, 60),
    command("View: Rotate Card Counterclockwise", When::Card, || Box::new(RotateCounterclockwise)).menu(CardMenu, 70),
    command("View: Toggle Project Panel", When::Always, || Box::new(ToggleLeftDock))
        .menu(ViewMenu, 20)
        .separated()
        .everywhere(),
    command("View: Focus Project Panel", When::Always, || Box::new(FocusProjectPanel)).menu(ViewMenu, 25).everywhere(),
    command("View: Toggle Agent Panel", When::Always, || Box::new(ToggleRightDock)).menu(ViewMenu, 30).everywhere(),
    command("View: Next Tab", When::Always, || Box::new(ActivateNextTab)).menu(ViewMenu, 100).separated().everywhere(),
    command("View: Previous Tab", When::Always, || Box::new(ActivatePreviousTab)).menu(ViewMenu, 110).everywhere(),
    command("View: Close Tab", When::Always, || Box::new(CloseActiveTab)).menu(File, 140).separated().everywhere(),
    // Tabs and panes (workspace/panes.rs)
    command("Tab: Close Others", When::Always, || Box::new(CloseOtherTabs)).everywhere(),
    command("Tab: Close Left", When::Always, || Box::new(CloseTabsToTheLeft)).everywhere(),
    command("Tab: Close Right", When::Always, || Box::new(CloseTabsToTheRight)).everywhere(),
    command("Tab: Close Clean", When::Always, || Box::new(CloseCleanTabs)).everywhere(),
    command("Tab: Close All", When::Always, || Box::new(CloseAllTabs)).menu(File, 150).everywhere(),
    command("Tab: Reopen Closed Tab", When::Always, || Box::new(ReopenClosedTab))
        .menu(File, 145)
        .label("Reopen Closed Tab")
        .everywhere(),
    // File ▸ Print…, as on macOS: the Print page (workspace/print_page.rs).
    command("File: Print…", When::Always, || Box::new(Print)).menu(File, 160).separated(),
    command("Tab: Pin / Unpin", When::Always, || Box::new(TogglePinTab)).everywhere(),
    command("Tab: Toggle Read-Only", When::Card, || Box::new(ToggleReadOnlyTab)),
    command("Tab: Move to Next Pane", When::Always, || Box::new(MoveTabToNextPane))
        .menu(ViewMenu, 136)
        .submenu("Editor Layout")
        .separated()
        .label("Move Tab to Next Pane")
        .everywhere(),
    command("Pane: Split Up", When::Always, || Box::new(SplitUp))
        .menu(ViewMenu, 130)
        .separated()
        .submenu("Editor Layout")
        .everywhere(),
    command("Pane: Split Down", When::Always, || Box::new(SplitDown))
        .menu(ViewMenu, 131)
        .submenu("Editor Layout")
        .everywhere(),
    command("Pane: Split Left", When::Always, || Box::new(SplitLeft))
        .menu(ViewMenu, 132)
        .submenu("Editor Layout")
        .everywhere(),
    command("Pane: Split Right", When::Always, || Box::new(SplitRight))
        .menu(ViewMenu, 133)
        .submenu("Editor Layout")
        .everywhere(),
    command("Pane: Close Pane", When::Always, || Box::new(ClosePane))
        .menu(ViewMenu, 135)
        .submenu("Editor Layout")
        .everywhere(),
    command("Pane: Close All Tabs and Panes", When::Always, || Box::new(CloseAllTabsAndPanes)).everywhere(),
    command("Pane: Focus Left", When::Always, || Box::new(ActivatePaneLeft)).everywhere(),
    command("Pane: Focus Right", When::Always, || Box::new(ActivatePaneRight)).everywhere(),
    command("Pane: Focus Up", When::Always, || Box::new(ActivatePaneUp)).everywhere(),
    command("Pane: Focus Down", When::Always, || Box::new(ActivatePaneDown)).everywhere(),
    command("View: Toggle Layout Overlay", When::Card, || Box::new(ToggleLayoutOverlay)),
    // App
    command("App: About", When::Always, || Box::new(ShowAbout)).menu(AppMenu, 5).label("About {app}").everywhere(),
    command("App: Settings", When::Always, || Box::new(OpenSettings))
        .menu(AppMenu, 10)
        .separated()
        .label("Settings…")
        .everywhere(),
    command("App: Quit", When::Always, || Box::new(Quit))
        .menu(AppMenu, 20)
        .separated()
        .label("Quit {app}")
        .everywhere(),
    // Edit: the text fields' own actions, so menu-only.
    command("Edit: Undo", When::MenuOnly, || Box::new(input::Undo)).menu(Edit, 10).os(OsAction::Undo).everywhere(),
    command("Edit: Redo", When::MenuOnly, || Box::new(input::Redo)).menu(Edit, 20).os(OsAction::Redo).everywhere(),
    command("Edit: Cut", When::MenuOnly, || Box::new(input::Cut))
        .menu(Edit, 30)
        .separated()
        .os(OsAction::Cut)
        .everywhere(),
    command("Edit: Copy", When::MenuOnly, || Box::new(input::Copy)).menu(Edit, 40).os(OsAction::Copy).everywhere(),
    command("Edit: Paste", When::MenuOnly, || Box::new(input::Paste)).menu(Edit, 50).os(OsAction::Paste).everywhere(),
    command("Edit: Select All", When::MenuOnly, || Box::new(input::SelectAll))
        .menu(Edit, 60)
        .os(OsAction::SelectAll)
        .everywhere(),
    command("Edit: Duplicate", When::MenuOnly, || Box::new(crate::deck_sections::DuplicateCards))
        .menu(Edit, 55)
        .enabled_if(|s| s.scope.deck_preview)
        .constructed(),
    // Window (workspace/window_menu.rs)
    command("Window: Minimize", When::Always, || Box::new(MinimizeWindow)).menu(Window, 10).everywhere(),
    command("Window: Zoom", When::Always, || Box::new(ZoomWindow)).menu(Window, 20).everywhere(),
    command("Window: Bring All to Front", When::Always, || Box::new(BringAllToFront))
        .menu(Window, 30)
        .separated()
        .everywhere(),
    // Play Mode: its own window (workspace/drafts.rs), on its start screen,
    // or in a mode, skipping it. The palette keeps the names it had in the
    // app menu.
    command("App: Play Mode", When::Always, || Box::new(OpenDrafts)).menu(PlayMenu, 10).label("Play Mode…"),
    command("App: Play Mode – Limited", When::Always, || Box::new(OpenPlayLimited))
        .menu(PlayMenu, 20)
        .separated()
        .label("Limited")
        .everywhere(),
    command("App: Play Mode – Constructed", When::Always, || Box::new(OpenPlayConstructed))
        .menu(PlayMenu, 30)
        .label("Constructed")
        .everywhere(),
    // Constructed (workspace/constructed/): its collections and decks, and Play
    // Mode's other pages.
    command("Decks: New Deck Collection…", When::Always, || Box::new(NewCollection)).menu(DecksMenu, 10).constructed(),
    command("Decks: New Deck…", When::Always, || Box::new(NewDeck))
        .menu(DecksMenu, 20)
        .enabled_if(|s| s.scope.collection)
        .constructed(),
    command("Decks: Paste Deck List…", When::Always, || Box::new(PasteDeckList))
        .menu(DecksMenu, 22)
        .enabled_if(|s| s.scope.collection)
        .constructed(),
    command("Decks: Import Deck…", When::Always, || Box::new(ImportDeck))
        .menu(DecksMenu, 24)
        .enabled_if(|s| s.scope.collection)
        .constructed(),
    command("Decks: Undo Import", When::Always, || Box::new(UndoImport))
        .menu(DecksMenu, 26)
        .enabled_if(|s| s.scope.imported)
        .constructed(),
    command("Decks: Undo Move or Copy", When::Always, || Box::new(UndoTransfer))
        .menu(DecksMenu, 28)
        .enabled_if(|s| s.scope.transferred)
        .constructed(),
    command("Decks: Cards Overview", When::Always, || Box::new(OpenFormatCards))
        .menu(DecksMenu, 30)
        .separated()
        .enabled_if(|s| s.scope.collection)
        .constructed(),
    command("Decks: Collection Overview", When::Always, || Box::new(OpenCollectionOverview))
        .menu(DecksMenu, 32)
        .enabled_if(|s| s.scope.collection)
        .constructed(),
    command("Decks: Edit Format's Sets…", When::Always, || Box::new(EditFormatSets))
        .menu(DecksMenu, 40)
        .enabled_if(|s| s.scope.collection)
        .constructed(),
    command("Decks: Rename Deck Collection…", When::Always, || Box::new(RenameCollection))
        .menu(DecksMenu, 50)
        .enabled_if(|s| s.scope.collection)
        .constructed(),
    // A collection is shared as a set is (docs/github.md): the rest is in the
    // GitHub menu.
    command("Decks: Share Deck Collection…", When::Always, || Box::new(ShareOnGitHub))
        .menu(DecksMenu, 52)
        .separated()
        .enabled_if(|s| s.scope.collection)
        .shown_if(|s| !s.shared() && !s.github_copy)
        .constructed(),
    command("Decks: Sync Now", When::Always, || Box::new(SyncNow))
        .menu(DecksMenu, 53)
        .separated()
        .shown_if(|s| s.shared())
        .constructed(),
    command("Decks: Stop Sharing…", When::Always, || Box::new(StopSharing))
        .menu(DecksMenu, 54)
        .shown_if(|s| s.shared())
        .constructed(),
    command("Decks: Delete Deck Collection", When::Always, || Box::new(DeleteCollection))
        .menu(DecksMenu, 60)
        .separated()
        .enabled_if(|s| s.scope.collection)
        .constructed(),
    command("Deck: Draw Seven", When::Always, || Box::new(DrawSeven))
        .menu(DecksMenu, 70)
        .separated()
        .enabled_if(|s| s.scope.deck)
        .constructed(),
    command("Deck: Play This Deck", When::Always, || Box::new(PlayThisDeck))
        .menu(DecksMenu, 80)
        .enabled_if(|s| s.scope.deck)
        .constructed(),
    command("Deck: Suggest Lands", When::Always, || Box::new(SuggestLands))
        .menu(DecksMenu, 90)
        .enabled_if(|s| s.scope.deck)
        .constructed(),
    command("Deck: Duplicate Deck…", When::Always, || Box::new(DuplicateDeck))
        .menu(DecksMenu, 100)
        .separated()
        .enabled_if(|s| s.scope.deck)
        .constructed(),
    command("Deck: Rename Deck…", When::Always, || Box::new(RenameDeck))
        .menu(DecksMenu, 110)
        .enabled_if(|s| s.scope.deck)
        .constructed(),
    command("Deck: Find Missing Cards…", When::Always, || Box::new(FindMissingCards))
        .menu(DecksMenu, 95)
        .enabled_if(|s| s.scope.deck)
        .constructed(),
    command("Deck: Copy Deck List", When::Always, || Box::new(CopyDeckList))
        .menu(DecksMenu, 112)
        .separated()
        .enabled_if(|s| s.scope.deck)
        .constructed(),
    command("Deck: Export to Cockatrice (.cod)…", When::Always, || Box::new(ExportDeck))
        .menu(DecksMenu, 114)
        .enabled_if(|s| s.scope.deck)
        .constructed(),
    command("Deck: Move Deck to Archive", When::Always, || Box::new(ArchiveDeck))
        .menu(DecksMenu, 120)
        .enabled_if(|s| s.scope.deck)
        .constructed(),
    // As a card's, in its menu (workspace/flags.rs).
    command("Deck: Flag for Review…", When::Always, || Box::new(FlagForReview))
        .menu(DecksMenu, 122)
        .separated()
        .enabled_if(|s| s.scope.deck)
        .constructed(),
    command("Deck: Clear Flag", When::Always, || Box::new(ClearFlag))
        .menu(DecksMenu, 124)
        .enabled_if(|s| s.scope.deck && s.card.flagged)
        .constructed(),
    command("Deck: Quick Add", When::Always, || Box::new(crate::deck_view::quick_add::QuickAdd))
        .menu(DecksMenu, 88)
        .enabled_if(|s| s.scope.deck_preview)
        .constructed(),
    command("View: Expand Deck Area", When::Always, || Box::new(crate::deck_sections::expand::ExpandDeckArea))
        .menu(ViewMenu, 55)
        .enabled_if(|s| s.scope.deck_preview)
        .constructed(),
    command("View: Show Flagged Decks", When::Always, || Box::new(ShowFlaggedCards)).menu(ViewMenu, 42).constructed(),
    command("Agent: Review Flagged Decks", When::Always, || Box::new(ReviewFlaggedCards)).needs_ai().constructed(),
    command("Decks: Archive…", When::Always, || Box::new(OpenArchive)).menu(DecksMenu, 130).separated().constructed(),
    command("Play Mode: Start Screen", When::Always, || Box::new(OpenPlayStart)).menu(PlayMenu, 15).constructed(),
    command("Play Mode: Constructed Games", When::Always, || Box::new(OpenConstructedGames))
        .menu(PlayMenu, 40)
        .constructed(),
    // Limited (workspace/limited/): on the active tab's set.
    command("Limited: Add Set…", When::Always, || Box::new(AddLimitedSet)).menu(LimitedMenu, 10).only_limited(),
    command("Limited: Draft Lobby", When::Always, || Box::new(OpenDraftLobby))
        .menu(LimitedMenu, 20)
        .separated()
        .enabled_if(|s| s.scope.limited_set)
        .only_limited(),
    command("Limited: Game Lobby", When::Always, || Box::new(OpenLimitedGames))
        .menu(LimitedMenu, 30)
        .enabled_if(|s| s.scope.limited_set)
        .only_limited(),
    command("Limited: Pick Order", When::Always, || Box::new(OpenPickOrder))
        .menu(LimitedMenu, 40)
        .separated()
        .enabled_if(|s| s.scope.limited_set)
        .only_limited(),
    command("Limited: Set Analytics", When::Always, || Box::new(OpenSetAnalytics))
        .menu(LimitedMenu, 50)
        .enabled_if(|s| s.scope.limited_set)
        .only_limited(),
    command("Limited: Remove Set from Limited", When::Always, || Box::new(RemoveLimitedSet))
        .menu(LimitedMenu, 60)
        .separated()
        .enabled_if(|s| s.scope.limited_set)
        .only_limited(),
    // The active tab's event (draft_view/commands.rs).
    command("Event: Pick to Main Deck", When::Always, || Box::new(EventAction(EventCommand::PickMain)))
        .menu(LimitedMenu, 70)
        .separated()
        .enabled_if(|s| s.scope.event.can(EventCommand::PickMain))
        .only_limited(),
    command("Event: Pick to Sideboard", When::Always, || Box::new(EventAction(EventCommand::PickSide)))
        .menu(LimitedMenu, 71)
        .enabled_if(|s| s.scope.event.can(EventCommand::PickSide))
        .only_limited(),
    command("Event: Pause Bots", When::Always, || Box::new(EventAction(EventCommand::PauseBots)))
        .menu(LimitedMenu, 72)
        .enabled_if(|s| s.scope.event.can(EventCommand::PauseBots))
        .only_limited(),
    command("Event: Resume Bots", When::Always, || Box::new(EventAction(EventCommand::ResumeBots)))
        .menu(LimitedMenu, 73)
        .enabled_if(|s| s.scope.event.can(EventCommand::ResumeBots))
        .only_limited(),
    command("Event: Suggest Deck", When::Always, || Box::new(EventAction(EventCommand::SuggestDeck)))
        .menu(LimitedMenu, 80)
        .separated()
        .enabled_if(|s| s.scope.event.can(EventCommand::SuggestDeck))
        .only_limited(),
    command("Event: Suggest Lands", When::Always, || Box::new(EventAction(EventCommand::SuggestLands)))
        .menu(LimitedMenu, 81)
        .enabled_if(|s| s.scope.event.can(EventCommand::SuggestLands))
        .only_limited(),
    command("Event: Draw Seven", When::Always, || Box::new(EventAction(EventCommand::DrawSeven)))
        .menu(LimitedMenu, 82)
        .enabled_if(|s| s.scope.event.can(EventCommand::DrawSeven))
        .only_limited(),
    command("Event: Save Build", When::Always, || Box::new(EventAction(EventCommand::SaveBuild)))
        .menu(LimitedMenu, 83)
        .enabled_if(|s| s.scope.event.can(EventCommand::SaveBuild))
        .only_limited(),
    command("Event: Play This Deck", When::Always, || Box::new(EventAction(EventCommand::PlayDeck)))
        .menu(LimitedMenu, 84)
        .enabled_if(|s| s.scope.event.can(EventCommand::PlayDeck))
        .only_limited(),
    command("Event: Reveal Table", When::Always, || Box::new(EventAction(EventCommand::RevealTable)))
        .menu(LimitedMenu, 85)
        .enabled_if(|s| s.scope.event.can(EventCommand::RevealTable))
        .only_limited(),
    command("Event: Copy Deck List", When::Always, || Box::new(EventAction(EventCommand::CopyDeckList)))
        .menu(LimitedMenu, 86)
        .enabled_if(|s| s.scope.event.can(EventCommand::CopyDeckList))
        .only_limited(),
    command("Event: Same Packs", When::Always, || Box::new(EventAction(EventCommand::SamePacks)))
        .menu(LimitedMenu, 90)
        .separated()
        .enabled_if(|s| s.scope.event.can(EventCommand::SamePacks))
        .only_limited(),
    command("Event: Close Event", When::Always, || Box::new(EventAction(EventCommand::Close)))
        .menu(LimitedMenu, 91)
        .enabled_if(|s| s.scope.event.can(EventCommand::Close))
        .only_limited(),
    command("View: Enter Full Screen", When::Always, || Box::new(ToggleDraftFullscreen))
        .menu(ViewMenu, 140)
        .separated()
        .label("{fullscreen}")
        .constructed()
        .and_limited(),
    // Help
    command("Help: Documentation", When::Always, || Box::new(OpenDocs)).menu(Help, 10).label("{app} Help").everywhere(),
    command("Help: Keyboard Shortcuts", When::Always, || Box::new(OpenShortcuts)).menu(Help, 20).everywhere(),
    command("Help: Set Up AI", When::Always, || Box::new(SetUpAi))
        .menu(Help, 25)
        .separated()
        .label("Set Up AI…")
        .everywhere(),
    command("Help: Set Up GitHub", When::Always, || Box::new(SetUpGitHub)).menu(Help, 26).label("Set Up GitHub…"),
    command("Help: AI Prompts", When::Always, || Box::new(OpenAiPrompts)).menu(Help, 30).separated().everywhere(),
    command("Help: Open Source Licenses", When::Always, || Box::new(OpenLicenses))
        .menu(Help, 35)
        .label("Open Source Licenses…")
        .everywhere(),
    // Only in an app that updates itself (crate::updates).
    command("Help: Check for Updates", When::Always, || Box::new(crate::updates::CheckForUpdates))
        .menu(Help, 40)
        .separated()
        .shown_if(|state| state.updates)
        .label("Check for Updates…")
        .everywhere(),
];

/// The keys bound to `action`, as the palette shows them ([`crate::keys`]); the
/// first binding when there are several.
pub fn keys_for(action: &dyn Action, cx: &App) -> String {
    crate::keys::first_binding(action, cx, crate::keys::keystroke)
}

#[cfg(test)]
mod tests;
